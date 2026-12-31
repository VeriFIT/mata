// Copyright (c) 2026 VeriFIT. GNU GPL v3. See LICENSE in the project root.

//! End-to-end tests of the `mata` binary: the commands, the exit statuses, and the stream each one writes.
//! Rust's standard library for Emscripten cannot spawn processes, so these tests do not run there.
#![cfg(not(target_os = "emscripten"))]

use std::ffi::OsStr;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

const NFA: &str = "@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q1\nq0 a q1\n";
const NFT: &str = "@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q0\n%Levels q0:0 q1:1\n%LevelsNum 2\nq0 a q1\nq1 b q0\n";

/// Two choices after `a`: a nondeterministic automaton, whose direct Hopcroft refinement would drop a branch.
const NONDETERMINISTIC_NFA: &str =
	"@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q2\nq0 a q1\nq0 a q2\nq1 a q2\n";

/// A temporary directory that removes itself, so every test owns its fixture files.
struct Workspace {
	path: PathBuf,
}

impl Workspace {
	fn new(label: &str) -> Workspace {
		static COUNTER: AtomicUsize = AtomicUsize::new(0);
		let path = std::env::temp_dir().join(format!(
			"mata-cli-test-{label}-{}-{}",
			std::process::id(),
			COUNTER.fetch_add(1, Ordering::Relaxed)
		));
		std::fs::create_dir_all(&path).expect("a temporary directory");
		Workspace { path }
	}

	/// Writes `content` to `name` and returns the path as the command line takes it.
	fn file(&self, name: &str, content: &str) -> String {
		let path = self.path.join(name);
		std::fs::write(&path, content).expect("a fixture file");
		path.to_str().expect("a UTF-8 path").to_owned()
	}

	fn join(&self, name: &str) -> String {
		self.path
			.join(name)
			.to_str()
			.expect("a UTF-8 path")
			.to_owned()
	}

	fn read(&self, name: &str) -> String {
		std::fs::read_to_string(self.path.join(name)).expect("a written file")
	}
}

impl Drop for Workspace {
	fn drop(&mut self) {
		let _ = std::fs::remove_dir_all(&self.path);
	}
}

fn mata<I, S>(arguments: I) -> Output
where
	I: IntoIterator<Item = S>,
	S: AsRef<OsStr>,
{
	Command::new(env!("CARGO_BIN_EXE_mata"))
		.args(arguments)
		.output()
		.expect("the mata binary runs")
}

fn mata_with_stdin<I, S>(arguments: I, stdin: &str) -> Output
where
	I: IntoIterator<Item = S>,
	S: AsRef<OsStr>,
{
	let mut child = Command::new(env!("CARGO_BIN_EXE_mata"))
		.args(arguments)
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.expect("the mata binary runs");
	child
		.stdin
		.take()
		.expect("a piped standard input")
		.write_all(stdin.as_bytes())
		.expect("the script is written");
	child.wait_with_output().expect("the mata binary finishes")
}

fn status(output: &Output) -> i32 {
	output.status.code().expect("an exit status")
}

fn stdout(output: &Output) -> String {
	String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
	String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Whether a line of `text` consists of `words`, however the help aligns them into columns.
fn lists(text: &str, words: &str) -> bool {
	let words: Vec<&str> = words.split_whitespace().collect();
	text.lines()
		.any(|line| line.split_whitespace().collect::<Vec<_>>() == words)
}

/// `text` with every run of whitespace made one space, so that a phrase the help wraps still matches.
fn one_line(text: &str) -> String {
	text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn help_lists_the_commands_and_ends_with_a_newline() {
	let output = mata(["--help"]);
	assert_eq!(status(&output), 0);
	let text = stdout(&output);
	assert!(text.contains("Usage: mata <COMMAND>"), "{text}");
	assert!(
		lists(
			&text,
			"script Run, check, or interactively evaluate a Mata Script"
		),
		"{text}"
	);
	assert!(
		lists(
			&text,
			"nfa Perform one NFA operation on automata in the .mata format"
		),
		"{text}"
	);
	assert!(!text.contains("generate-manpages"), "{text}");
	assert!(
		text.ends_with('\n'),
		"the help text ends with a newline: {text:?}"
	);
	assert!(stderr(&output).is_empty(), "{}", stderr(&output));

	// Without a command, the help goes to standard error as a usage error.
	let output = mata(Vec::<&str>::new());
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("Usage: mata <COMMAND>"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn subcommand_help_documents_the_options() {
	let text = stdout(&mata(["help", "script", "run"]));
	assert!(text.contains("--expression <TEXT>"), "{text}");
	assert!(text.contains("--input <NAME=PATH>"), "{text}");
	assert!(text.contains("--output <PATH>"), "{text}");

	let text = stdout(&mata(["script", "check", "--help"]));
	assert!(text.contains("checked: <path>"), "{text}");
}

#[test]
fn nfa_help_lists_only_the_operations_a_command_line_can_call() {
	let output = mata(["nfa", "--help"]);
	assert_eq!(status(&output), 0);
	let text = stdout(&output);
	assert!(lists(&text, "trim NFA"), "{text}");
	assert!(
		lists(&text, "union-nondeterministic NFA NFA [NFA…]"),
		"{text}"
	);
	assert!(lists(&text, "included? NFA NFA"), "{text}");
	assert!(!text.contains("literal"), "{text}");
	assert!(!text.contains("list:"), "{text}");
	let text = stdout(&mata(["nfa", "included?", "--help"]));
	assert!(text.contains("algorithm=antichains|naive"), "{text}");
}

#[test]
fn the_manual_pages_and_the_completions_come_from_the_command_line() {
	let workspace = Workspace::new("manpages");
	let directory = workspace.path.join("man");
	let output = mata(["generate-manpages".as_ref(), directory.as_os_str()]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let page = std::fs::read_to_string(directory.join("mata-script-run.1"))
		.expect("the page of `script run`");
	assert!(page.contains("expression"), "{page}");
	let page = std::fs::read_to_string(directory.join("mata-nfa.1")).expect("the page of `nfa`");
	// roff writes a hyphen as `\-`.
	assert!(
		page.contains("\\fBunion\\-nondeterministic\\fR NFA NFA"),
		"{page}"
	);
	assert!(page.contains("algorithm=antichains|naive"), "{page}");
	assert!(directory.join("mata.1").is_file());
	// The operations are listed on the page of their namespace, not on pages of their own.
	assert!(!directory.join("mata-nfa-trim.1").exists());

	let output = mata(["completions", "bash"]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert!(
		stdout(&output).contains("union-nondeterministic"),
		"{}",
		stdout(&output)
	);
}

#[test]
fn formats_lists_every_format_feature_and_operation() {
	let output = mata(["formats"]);
	assert_eq!(status(&output), 0);
	let text = stdout(&output);
	assert!(
		text.starts_with("format mata\nformat dot\nformat regex\n"),
		"{text}"
	);
	assert!(text.contains("feature hints implemented\n"), "{text}");
	assert!(
		text.contains("feature loops-and-recursion implemented\n"),
		"{text}"
	);
	assert!(text.contains("feature trace implemented\n"), "{text}");
	assert!(text.contains("operation nfa:trim (1 operand)\n"), "{text}");
	assert!(
		text.contains("operation nft:apply (2 operands)\n"),
		"{text}"
	);
}

#[test]
fn run_prints_the_value_of_an_expression() {
	let output = mata(["script", "run", "--expression", "(print (+ 1 2))"]);
	assert_eq!(status(&output), 0);
	assert_eq!(stdout(&output), "3\n");
}

#[test]
fn run_reads_positional_inputs_as_the_inputs_list() {
	let workspace = Workspace::new("positional");
	let first = workspace.file("first.mata", NFA);
	let second = workspace.file("second.mata", NFA);
	let output = mata([
		"script",
		"run",
		"--expression",
		"(print inputs)\n(print $2)",
		"--",
		&first,
		&second,
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), format!("{first}\n{second}\n{second}\n"));
}

#[test]
fn run_loads_a_named_input_at_its_declaration() {
	let workspace = Workspace::new("named");
	let nfa = workspace.file("a.mata", NFA);
	let input = format!("lhs={nfa}");
	let output = mata([
		"script",
		"run",
		"--expression",
		"(declare-input lhs Nfa)\n(print (nfa:number-of-states lhs))",
		"--input",
		&input,
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "2\n");
}

#[test]
fn run_writes_the_output_to_the_given_file() {
	let workspace = Workspace::new("output");
	let path = workspace.join("out.txt");
	let output = mata([
		"script",
		"run",
		"--expression",
		"(print 42)",
		"--output",
		&path,
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert!(stdout(&output).is_empty(), "{}", stdout(&output));
	assert_eq!(workspace.read("out.txt"), "42\n");
}

#[test]
fn check_splits_the_report_between_the_streams() {
	let workspace = Workspace::new("check");
	let script = workspace.file(
		"ok.matasc",
		"(mata-script \"0.1.0\")\n(declare-input lhs Nfa)\n(print (nfa:number-of-states lhs))\n",
	);
	let output = mata(["script", "check", &script]);
	assert_eq!(status(&output), 0);
	assert_eq!(stdout(&output), format!("checked: {script}\n"));
	assert_eq!(stderr(&output), "termination: guaranteed\n");
}

#[test]
fn check_warns_about_an_unused_declaration_without_failing() {
	let workspace = Workspace::new("unused");
	let script = workspace.file(
		"unused.matasc",
		"(declare-input lhs Nfa)\n(declare-input rhs Nfa)\n(print (nfa:number-of-states lhs))\n",
	);
	let output = mata(["script", "check", &script]);
	assert_eq!(status(&output), 0);
	assert_eq!(stdout(&output), format!("checked: {script}\n"));
	let text = stderr(&output);
	assert!(text.contains("termination: guaranteed"), "{text}");
	assert!(text.contains("unused declaration 'rhs'"), "{text}");
}

#[test]
fn check_reports_where_a_call_has_the_wrong_number_of_arguments() {
	let output = mata([
		"script",
		"check",
		"--expression",
		"(print (nfa:trim (nfa:create-empty-string-nfa) (nfa:create-empty-string-nfa)))",
	]);
	assert_eq!(status(&output), 2);
	let text = stderr(&output);
	assert!(text.starts_with("mata: "), "{text}");
	assert!(
		text.contains("'nfa:trim' takes 1 arguments, 2 given at 1:"),
		"{text}"
	);
}

#[test]
fn check_rejects_a_pipeline_step_that_names_the_enclosing_function_when_the_loops_option_is_off() {
	let output = mata([
		"script",
		"check",
		"--expression",
		"(set-option :loops-and-recursion false)\n(define (f x) (-> x f))",
	]);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output)
			.contains("'f' calls itself; recursion needs (set-option :loops-and-recursion true)"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn a_pipeline_step_that_names_the_enclosing_function_takes_the_termination_guarantee_away() {
	let output = mata([
		"script",
		"check",
		"--expression",
		"(mata-script \"0.1.0\")\n(define (f x) (-> x f))",
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stderr(&output), "termination: not-guaranteed\n");
}

#[test]
fn run_keeps_a_local_definition_that_hides_the_function_name() {
	let output = mata([
		"script",
		"run",
		"--expression",
		"(define (f)\n(define f 1)\nf)\n(print (f))",
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "1\n");
}

#[test]
fn run_without_the_check_rejects_an_empty_loop_form() {
	let output = mata(["script", "run", "--no-check", "--expression", "(loop ())"]);
	assert_eq!(status(&output), 2);
	assert!(stdout(&output).is_empty(), "{}", stdout(&output));
	assert!(
		stderr(&output).contains("loop needs a binding list"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn check_rejects_a_self_call_when_the_loops_option_is_off() {
	let output = mata([
		"script",
		"check",
		"--expression",
		"(set-option :loops-and-recursion false)\n(define (f x) (f x))",
	]);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output)
			.contains("'f' calls itself; recursion needs (set-option :loops-and-recursion true)"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn check_reports_a_function_value_that_can_escape() {
	let output = mata([
		"script",
		"check",
		"--expression",
		"(mata-script \"0.1.0\") (define (mk n) (lambda (x) (+ x n)))",
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "checked: <expression>\n");
	assert_eq!(stderr(&output), "termination: not-guaranteed\n");
}

#[test]
fn a_failed_assertion_exits_one_and_names_its_place() {
	let output = mata([
		"script",
		"run",
		"--expression",
		"(assert (= 1 1))\n(assert (= 1 2))",
	]);
	assert_eq!(status(&output), 1);
	assert_eq!(stderr(&output), "mata: assertion failed at 2:1\n");
	assert!(stdout(&output).is_empty(), "{}", stdout(&output));
}

#[test]
fn a_parse_error_exits_two_with_its_place() {
	let output = mata(["script", "run", "--expression", "(print "]);
	assert_eq!(status(&output), 2);
	assert_eq!(stderr(&output), "mata: expected expression at 1:8\n");
}

#[test]
fn a_timing_record_has_the_label_and_six_fractional_digits() {
	let output = mata(["script", "run", "--expression", "(time \"label\" (+ 1 1))"]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let text = stdout(&output);
	let rest = text
		.strip_prefix("label: ")
		.unwrap_or_else(|| panic!("a timing record, found {text:?}"));
	let seconds = rest.trim_end_matches('\n');
	let (whole, fraction) = seconds.split_once('.').expect("a decimal point");
	assert!(whole.chars().all(|c| c.is_ascii_digit()), "{seconds}");
	assert_eq!(fraction.len(), 6, "{seconds}");
	assert!(fraction.chars().all(|c| c.is_ascii_digit()), "{seconds}");
}

/// The seconds of a timing record `label: seconds`, checked to have `digits` fractional digits.
fn timing_record(line: &str, label: &str, digits: usize) {
	let seconds = line
		.strip_prefix(&format!("{label}: "))
		.unwrap_or_else(|| panic!("a timing record of {label}, found {line:?}"));
	let (whole, fraction) = seconds.split_once('.').expect("a decimal point");
	assert!(whole.chars().all(|c| c.is_ascii_digit()), "{seconds}");
	assert_eq!(fraction.len(), digits, "{seconds}");
	assert!(fraction.chars().all(|c| c.is_ascii_digit()), "{seconds}");
}

#[test]
fn time_repeat_auto_prints_the_first_evaluation_and_one_record_per_time_form() {
	let workspace = Workspace::new("time-repeat");
	let nfa = workspace.file("a.mata", NFA);
	// A fast body, which is evaluated again many times; `a` is used once, so `:optimize` would move it.
	let script = "(set-option :time-repeat \"auto\")\n(set-option :optimize true)\n\
	              (declare-input a Nfa)\n(print (get-option :time-repeat))\n\
	              (define n (time \"outer\"\n\
	                (echo \"inside\")\n\
	                (check \"nested\" true)\n\
	                (assert false)\n\
	                (time \"inner\" (nfa:number-of-states (nfa:trim a)))))\n\
	              (set-option :time-operations true)\n\
	              (time \"operations\" (nfa:trim a))\n\
	              (print n)";
	let output = mata(["script", "run", "--expression", script, &nfa]);
	assert_eq!(status(&output), 1, "{}", stderr(&output));
	assert_eq!(stderr(&output), "mata: assertion failed at 5:1\n");
	let text = stdout(&output);
	let lines: Vec<&str> = text.lines().collect();
	assert_eq!(lines.len(), 8, "{text}");
	assert_eq!(lines[..3], ["auto", "inside", "nested: true"], "{text}");
	timing_record(lines[3], "inner", 9);
	timing_record(lines[4], "outer", 9);
	timing_record(lines[5], "nfa:trim", 6);
	timing_record(lines[6], "operations", 9);
	assert_eq!(lines[7], "2", "{text}");
	let once = mata([
		"script",
		"run",
		"--expression",
		"(print (get-option :time-repeat))",
	]);
	assert_eq!(stdout(&once), "once\n", "{}", stderr(&once));
}

/// A script that leaves the witness of a failed inclusion of `a` in `b`, then runs `body` in a fast
/// `time` under `:time-repeat "auto"` and prints its value, then runs `after`.
fn witness_script(body: &str, after: &str) -> String {
	format!(
		"(set-option :time-repeat \"auto\")\n(set-option :produce-witnesses true)\n\
		 (declare-input a Nfa)\n(declare-input b Nfa)\n(print (nfa:included? a b))\n\
		 (print (time \"t\" {body}))\n{after}"
	)
}

#[test]
fn time_repeat_auto_starts_every_repetition_from_the_witness_of_the_first() {
	let workspace = Workspace::new("time-repeat-witness");
	let a = workspace.file("a.mata", NFA);
	let b = workspace.file(
		"b.mata",
		"@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q1\nq0 b q1\n",
	);
	// The first evaluation takes the second branch, which clears the witness. A repetition from the
	// cleared witness would take the first branch and read standard input, which is for a later form.
	let output = mata_with_stdin(
		[
			"script",
			"run",
			"--expression",
			&witness_script(
				"(if (none? (get-witness)) (do (nfa:load \"-\") true) (nfa:deterministic? a))",
				"(print (nfa:number-of-states (nfa:load \"-\")))",
			),
			&a,
			&b,
		],
		NFA,
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let text = stdout(&output);
	let lines: Vec<&str> = text.lines().collect();
	assert_eq!(lines.len(), 4, "{text}");
	assert_eq!(lines[0], "false", "{text}");
	timing_record(lines[1], "t", 9);
	assert_eq!(lines[2..], ["true", "2"], "{text}");
	// Repetitions that alternated between the branches would leave the witness of the last one.
	let output = mata([
		"script",
		"run",
		"--expression",
		&witness_script(
			"(if (none? (get-witness)) (nfa:included? a b) (nfa:deterministic? a))",
			"(print (none? (get-witness)))",
		),
		&a,
		&b,
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let text = stdout(&output);
	let lines: Vec<&str> = text.lines().collect();
	assert_eq!(lines.len(), 4, "{text}");
	timing_record(lines[1], "t", 9);
	assert_eq!(lines[2..], ["true", "true"], "{text}");
}

#[test]
fn time_repeat_auto_evaluates_a_body_that_reads_standard_input_once() {
	let output = mata_with_stdin(
		[
			"script",
			"run",
			"--expression",
			"(set-option :time-repeat \"auto\")\n\
			 (print (nfa:number-of-states (time \"parsing\" (nfa:load \"-\"))))",
		],
		NFA,
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let text = stdout(&output);
	let lines: Vec<&str> = text.lines().collect();
	assert_eq!(lines.len(), 2, "{text}");
	timing_record(lines[0], "parsing", 9);
	assert_eq!(lines[1], "2", "{text}");
}

#[test]
fn time_repeat_auto_keeps_the_file_the_first_evaluation_writes() {
	let workspace = Workspace::new("time-repeat-write");
	let a = workspace.file("a.mata", NFA);
	let b = workspace.file(
		"b.mata",
		"@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q1\nq0 b q1\n",
	);
	let witness = workspace.join("witness.txt");
	// `nfa:deterministic?` clears the witness, so an evaluation after the first would write `none`.
	let script = format!(
		"(set-option :time-repeat \"auto\")\n(set-option :produce-witnesses true)\n\
		 (declare-input a Nfa)\n(declare-input b Nfa)\n(print (nfa:included? a b))\n\
		 (time \"t\" (write (get-witness) \"{witness}\") (nfa:deterministic? a))"
	);
	let output = mata(["script", "run", "--expression", &script, &a, &b]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(workspace.read("witness.txt"), "a\n");
}

#[test]
fn time_repeat_rejects_a_value_other_than_once_or_auto() {
	let script = "(set-option :time-repeat \"twice\")\n(print 1)";
	for checked in [true, false] {
		let output = run_script(script, checked, &[]);
		assert_eq!(status(&output), 2, "{}", stdout(&output));
		assert!(stdout(&output).is_empty(), "{}", stdout(&output));
		assert!(
			stderr(&output)
				.contains("unknown :time-repeat 'twice'; expected \"once\" or \"auto\" at 1:1"),
			"{}",
			stderr(&output)
		);
	}
}

#[test]
fn a_direct_operation_reads_a_file_and_pipes_into_the_next_command() {
	let workspace = Workspace::new("direct");
	let nfa = workspace.file("a.mata", NFA);
	let trimmed = mata(["nfa", "trim", &nfa]);
	assert_eq!(status(&trimmed), 0, "{}", stderr(&trimmed));
	assert_eq!(stdout(&trimmed), NFA);

	let counted = mata_with_stdin(["nfa", "number-of-states", "-"], &stdout(&trimmed));
	assert_eq!(status(&counted), 0, "{}", stderr(&counted));
	assert_eq!(stdout(&counted), "2\n");
}

#[test]
fn a_direct_query_exits_zero_for_true_and_one_for_false() {
	let workspace = Workspace::new("query");
	let nfa = workspace.file("a.mata", NFA);
	let output = mata(["nfa", "language-empty?", &nfa]);
	assert_eq!(status(&output), 1);
	assert_eq!(stdout(&output), "false\n");

	let output = mata(["nfa", "number-of-states", &nfa]);
	assert_eq!(status(&output), 0);
	assert_eq!(stdout(&output), "2\n");
}

#[test]
fn a_direct_operation_writes_to_the_given_file() {
	let workspace = Workspace::new("direct-output");
	let nfa = workspace.file("a.mata", NFA);
	let path = workspace.join("count.txt");
	let output = mata(["nfa", "number-of-states", &nfa, "--output", &path]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert!(stdout(&output).is_empty(), "{}", stdout(&output));
	assert_eq!(workspace.read("count.txt"), "2\n");
}

#[test]
fn convert_round_trips_an_nfa_through_dot() {
	let workspace = Workspace::new("convert-nfa");
	let nfa = workspace.file("a.mata", NFA);
	let dot = mata(["convert", &nfa]);
	assert_eq!(status(&dot), 0, "{}", stderr(&dot));
	let text = stdout(&dot);
	assert!(text.contains("0 -> 1 [label=\"a\"];"), "{text}");
	assert!(text.contains("i0 -> 0;"), "{text}");

	let back = mata_with_stdin(["convert", "--from", "dot", "--to", "mata", "-"], &text);
	assert_eq!(status(&back), 0, "{}", stderr(&back));
	assert_eq!(stdout(&back), NFA);
}

#[test]
fn convert_round_trips_a_transducer_through_dot() {
	let workspace = Workspace::new("convert-nft");
	let nft = workspace.file("t.nft.mata", NFT);
	let dot = mata(["convert", &nft]);
	assert_eq!(status(&dot), 0, "{}", stderr(&dot));
	let text = stdout(&dot);
	assert!(text.contains("0 [label=\"0:0\"];"), "{text}");
	assert!(text.contains("1 [label=\"1:1\"];"), "{text}");

	let back = mata_with_stdin(["convert", "--from", "dot", "--to", "mata", "-"], &text);
	assert_eq!(status(&back), 0, "{}", stderr(&back));
	assert_eq!(stdout(&back), NFT);

	let again = mata_with_stdin(["convert", "--from", "dot", "--to", "dot", "-"], &text);
	assert_eq!(status(&again), 0, "{}", stderr(&again));
	assert_eq!(stdout(&again), text);
}

#[test]
fn convert_writes_one_file_per_input_into_a_directory() {
	let workspace = Workspace::new("convert-directory");
	let first = workspace.file("first.mata", NFA);
	let second = workspace.file("second.mata", NFA);
	let directory = workspace.join("out");
	std::fs::create_dir(&directory).expect("a directory for the conversions");
	let output = mata([
		"convert", "--to", "dot", &first, &second, "--output", &directory,
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert!(stdout(&output).is_empty(), "{}", stdout(&output));
	for name in ["first.dot", "second.dot"] {
		let converted = std::fs::read_to_string(std::path::Path::new(&directory).join(name))
			.unwrap_or_else(|e| panic!("{name}: {e}"));
		assert!(
			converted.starts_with("digraph finiteAutomaton {"),
			"{converted}"
		);
	}
}

#[test]
fn convert_rejects_inputs_of_different_kinds() {
	let workspace = Workspace::new("convert-mixed");
	let nfa = workspace.file("a.mata", NFA);
	let nft = workspace.file("t.nft.mata", NFT);
	let output = mata(["convert", "--to", "mata", &nfa, &nft]);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("holds an NFT, but the first input holds an NFA"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn convert_writes_a_regex_for_an_nfa() {
	let workspace = Workspace::new("convert-regex");
	let nfa = workspace.file("a.mata", NFA);
	let output = mata(["convert", "--to", "regex", &nfa]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "a\n");

	let directory = workspace.join("out");
	std::fs::create_dir(&directory).expect("a directory for the conversions");
	let output = mata(["convert", "--to", "regex", &nfa, "--output", &directory]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(workspace.read("out/a.regex"), "a\n");
}

#[test]
fn convert_regex_mode_readable_shortens_the_regex() {
	let workspace = Workspace::new("convert-regex-mode");
	let nfa = workspace.file(
		"a.mata",
		"@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q0 q1\nq0 97 q1\nq1 97 q1\nq1 98 q0\n",
	);
	for (mode, regex) in [
		(None, "(a+b)*a*\n"),
		(Some("fast"), "(a+b)*a*\n"),
		(Some("readable"), "(ab?)*\n"),
	] {
		let mut arguments = vec!["convert", "--to", "regex", &nfa];
		arguments.extend(mode.iter().flat_map(|mode| ["--regex-mode", mode]));
		let output = mata(arguments);
		assert_eq!(status(&output), 0, "{}", stderr(&output));
		assert_eq!(stdout(&output), regex, "{mode:?}");
	}

	let output = mata(["convert", "--to", "dot", "--regex-mode", "readable", &nfa]);
	assert_eq!(status(&output), 2);
	assert_eq!(
		stderr(&output),
		"mata: --regex-mode is only for --to regex or smtlib\n"
	);
}

#[test]
fn convert_readable_state_limit_selects_fast_only_above_the_limit() {
	let workspace = Workspace::new("convert-regex-state-limit");
	let nfa = workspace.file(
		"a.mata",
		"@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q0 q1\nq0 97 q1\nq1 97 q1\nq1 98 q0\n",
	);
	let fallback = mata([
		"convert",
		"--to",
		"regex",
		"--regex-mode",
		"readable",
		"--readable-state-limit",
		"1",
		&nfa,
	]);
	assert_eq!(status(&fallback), 0, "{}", stderr(&fallback));
	assert_eq!(stdout(&fallback), "(a+b)*a*\n");
	assert!(stderr(&fallback).contains("readable regex skipped"));
	let readable = mata([
		"convert",
		"--to",
		"regex",
		"--regex-mode",
		"readable",
		"--readable-state-limit",
		"2",
		&nfa,
	]);
	assert_eq!(status(&readable), 0, "{}", stderr(&readable));
	assert_eq!(stdout(&readable), "(ab?)*\n");
	assert_eq!(stderr(&readable), "");
	let invalid = mata([
		"convert",
		"--to",
		"regex",
		"--readable-state-limit",
		"1",
		&nfa,
	]);
	assert_eq!(status(&invalid), 2);
}

#[test]
fn convert_and_direct_operation_emit_smtlib_regex() {
	let workspace = Workspace::new("convert-smtlib");
	let nfa = workspace.file("a.mata", NFA);
	for mode in ["fast", "readable"] {
		let converted = mata(["convert", "--to", "smtlib", "--regex-mode", mode, &nfa]);
		assert_eq!(status(&converted), 0, "{}", stderr(&converted));
		assert_eq!(stdout(&converted), "(str.to_re \"a\")\n");
		let hint = format!("mode={mode}");
		let direct = mata(["nfa", "print-to-smtlib-regex", &nfa, "--hint", &hint]);
		assert_eq!(status(&direct), 0, "{}", stderr(&direct));
		assert_eq!(stdout(&direct), "(str.to_re \"a\")\n");
	}
}

#[test]
fn convert_regex_uses_each_input_alphabet() {
	let workspace = Workspace::new("convert-regex-alphabets");
	let named = workspace.file("named.mata", NFA);
	let numeric = workspace.file(
		"numeric.mata",
		"@NFA-explicit\n%Initial q0\n%Final q1\nq0 97 q1\n",
	);
	let output = mata(["convert", "--to", "regex", &named, &numeric]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "a\n\na\n");
}

#[test]
fn a_regex_rejects_a_symbol_name_that_is_not_one_character() {
	let workspace = Workspace::new("print-regex-name");
	let nfa = workspace.file(
		"ab.mata",
		"@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q1\nq0 ab q1\n",
	);
	let output = mata(["nfa", "print-to-regex", &nfa]);
	assert_eq!(status(&output), 2);
	assert_eq!(
		stderr(&output),
		"mata: print_to_regex: the name 'ab' of symbol 0 is not a single character\n"
	);

	let output = mata(["convert", "--to", "regex", &nfa]);
	assert_eq!(status(&output), 2);
	assert_eq!(
		stderr(&output),
		"mata: print_to_regex: the name 'ab' of symbol 0 is not a single character\n"
	);
}

#[test]
fn convert_rejects_regex_output_for_a_transducer() {
	let workspace = Workspace::new("convert-regex-nft");
	let nft = workspace.file("t.nft.mata", NFT);
	let output = mata(["convert", "--to", "regex", &nft]);
	assert_eq!(status(&output), 2);
	assert_eq!(
		stderr(&output),
		"mata: the input holds an NFT; regex output is for NFAs only\n"
	);
}

#[test]
fn convert_reads_regex_from_stdin_and_round_trips_each_format() {
	let workspace = Workspace::new("convert-regex-input");
	let pattern = "a(b|c)*";
	let expected = mata(["nfa", "create-from-regex", pattern]);
	assert_eq!(status(&expected), 0, "{}", stderr(&expected));
	let expected = workspace.file("expected.mata", &stdout(&expected));

	for format in ["mata", "dot", "regex"] {
		let converted = mata_with_stdin(
			[
				"convert", "--from", "regex", "--to", format, "--kind", "nfa",
			],
			&format!("{pattern}\n"),
		);
		assert_eq!(status(&converted), 0, "{}", stderr(&converted));
		let actual = if format == "mata" {
			converted
		} else {
			mata_with_stdin(
				["convert", "--from", format, "--to", "mata"],
				&stdout(&converted),
			)
		};
		assert_eq!(status(&actual), 0, "{}", stderr(&actual));
		let path = workspace.file("actual.mata", &stdout(&actual));
		let equivalent = mata(["nfa", "equivalent", &expected, &path]);
		assert_eq!(status(&equivalent), 0, "{format}: {}", stderr(&equivalent));
		assert_eq!(stdout(&equivalent), "true\n", "{format}");
	}
}

#[test]
fn convert_regex_preserves_whitespace_except_one_final_newline() {
	let workspace = Workspace::new("convert-regex-whitespace");
	for (index, (input, pattern)) in [(" a \n", " a "), (" a \n\n", " a \n"), ("", ""), ("a", "a")]
		.into_iter()
		.enumerate()
	{
		let converted = mata_with_stdin(["convert", "--from", "regex", "--to", "mata"], input);
		assert_eq!(status(&converted), 0, "{}", stderr(&converted));
		let expected = mata(["nfa", "create-from-regex", pattern]);
		assert_eq!(status(&expected), 0, "{}", stderr(&expected));
		let actual_path = workspace.file(&format!("actual{index}.mata"), &stdout(&converted));
		let expected_path = workspace.file(&format!("expected{index}.mata"), &stdout(&expected));
		let equivalent = mata(["nfa", "equivalent", &actual_path, &expected_path]);
		assert_eq!(status(&equivalent), 0, "{input:?}: {}", stderr(&equivalent));
		assert_eq!(stdout(&equivalent), "true\n", "{input:?}");
	}
}

#[test]
fn convert_reads_regex_files_and_rejects_bad_inputs() {
	let workspace = Workspace::new("convert-regex-files");
	let first = workspace.file("first.regex", "a+\n");
	let second = workspace.file("second.regex", "b*");
	let directory = workspace.join("out");
	std::fs::create_dir(&directory).expect("a directory for the conversions");
	let output = mata([
		"convert", "--from", "regex", "--to", "regex", "--output", &directory, &first, &second,
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	for name in ["first.regex", "second.regex"] {
		let text = workspace.read(&format!("out/{name}"));
		let back = mata_with_stdin(["convert", "--from", "regex", "--to", "mata"], &text);
		assert_eq!(status(&back), 0, "{}", stderr(&back));
	}

	let invalid = mata_with_stdin(["convert", "--from", "regex"], "(");
	assert_eq!(status(&invalid), 2);
	assert!(
		stderr(&invalid).contains("invalid regex"),
		"{}",
		stderr(&invalid)
	);
	let nft = mata_with_stdin(["convert", "--from", "regex", "--kind", "nft"], "a");
	assert_eq!(status(&nft), 2);
	assert!(
		stderr(&nft).contains("regex input is for NFAs only"),
		"{}",
		stderr(&nft)
	);
	let repeated = mata_with_stdin(["convert", "--from", "regex", "-", "-"], "a");
	assert_eq!(status(&repeated), 2);
	assert!(stderr(&repeated).contains("standard input can be read only once"));
}

#[test]
fn repl_writes_the_value_of_every_form_read_from_standard_input() {
	let output = mata_with_stdin(
		["script", "repl"],
		"(nfa:number-of-states (nfa:create-from-regex \"a\"))\n",
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "2\n");
}

#[test]
fn the_language_binds_functions_lists_and_conditionals() {
	let script = "(define (mk n) (lambda (x) (+ x n)))\n\
	              (define add2 (mk 2))\n\
	              (print (add2 5))\n\
	              (print (let ((a 1) (b 2)) (+ a b)))\n\
	              (print (cond ((= 1 2) 3) (else 4)))\n\
	              (print (list:map (lambda (y) (+ y 1)) (list 1 2)))";
	let output = mata(["script", "run", "--expression", script]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "7\n3\n4\n2\n3\n");
}

#[test]
fn a_literal_builds_an_automaton_and_keeps_the_level_of_each_state() {
	let output = mata([
		"script",
		"run",
		"--expression",
		"(print (nfa:number-of-states (nfa:literal :initial (q0) :final (q1) :transitions ((q0 a q1)))))",
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "2\n");

	let output = mata([
		"script",
		"run",
		"--expression",
		"(print (nft:print-to-mata (nft:literal :levels 2 :initial (q0) :final (q0) :states ((q1 1)) :transitions ((q0 a q1) (q1 b q0)))))",
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let text = stdout(&output);
	assert!(text.contains("%Levels q0:0 q1:1\n"), "{text}");
	assert!(text.contains("%LevelsNum 2\n"), "{text}");
}

#[test]
fn a_literal_rejects_a_keyword_it_does_not_take() {
	let output = mata([
		"script",
		"run",
		"--expression",
		"(nfa:literal :initial (q0) :final (q1) :bogus (x))",
	]);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("'nfa:literal' has no keyword ':bogus'"),
		"{}",
		stderr(&output)
	);
}

const OTHER_NFA: &str = "@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q0\nq0 b q0\n";

#[test]
fn run_checks_the_whole_script_before_it_runs_anything() {
	let output = mata([
		"script",
		"run",
		"--expression",
		"(print 1)\n(nfa:determinizee 2)",
	]);
	assert_eq!(status(&output), 2);
	assert!(stdout(&output).is_empty(), "{}", stdout(&output));
	assert_eq!(
		stderr(&output),
		"mata: unknown name 'nfa:determinizee' at 2:1\n"
	);
}

#[test]
fn run_without_the_check_runs_forms_until_one_fails() {
	let output = mata([
		"script",
		"run",
		"--no-check",
		"--expression",
		"(print 1)\n(nfa:determinizee 2)\n(print 3)",
	]);
	assert_eq!(status(&output), 2);
	assert_eq!(stdout(&output), "1\n");
	assert_eq!(
		stderr(&output),
		"mata: unknown name 'nfa:determinizee' at 2:1\n"
	);
}

#[test]
fn run_without_the_check_still_rejects_an_unknown_required_feature() {
	let output = mata([
		"script",
		"run",
		"--no-check",
		"--expression",
		"(mata-script \"0.1.0\" :requires (no-such-feature))\n(print 1)",
	]);
	assert_eq!(status(&output), 2);
	assert!(stdout(&output).is_empty(), "{}", stdout(&output));
	assert!(
		stderr(&output).contains("unknown feature 'no-such-feature'"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn a_pipeline_application_step_counts_the_piped_value_as_its_first_argument() {
	let script = "(mata-script \"0.1.0\")\n(set-option :alphabet \"bytes\")\n(define a (nfa:create-from-regex \"a\"))\n\
	              (print (-> a nfa:determinize (nfa:in-language? (word \"a\"))))";
	let checked = mata(["script", "check", "--expression", script]);
	assert_eq!(status(&checked), 0, "{}", stderr(&checked));
	let run = mata(["script", "run", "--expression", script]);
	assert_eq!(stdout(&run), "true\n");

	let wrong = mata([
		"script",
		"check",
		"--expression",
		"(-> (nfa:create-empty-string-nfa) (nfa:trim 1))",
	]);
	assert_eq!(status(&wrong), 2);
	assert!(
		stderr(&wrong).contains("'nfa:trim' takes 1 arguments, 2 given"),
		"{}",
		stderr(&wrong)
	);
}

#[test]
fn a_literal_is_not_a_direct_command() {
	let workspace = Workspace::new("literal-direct");
	let nfa = workspace.file("a.mata", NFA);
	let output = mata(["nfa", "literal", &nfa]);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("operands that a command line cannot give"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn a_binary_operation_folds_more_operands_from_the_left() {
	let workspace = Workspace::new("fold");
	let a = workspace.file("a.mata", NFA);
	let b = workspace.file("b.mata", OTHER_NFA);
	let script = "(declare-inputs xs (List Nfa))\n\
	              (print (nfa:language-empty? (nfa:intersection (list:nth xs 0) (list:nth xs 0) (list:nth xs 1))))\n\
	              (print (nfa:language-empty? (nfa:intersection (list:nth xs 0) (list:nth xs 0) (list:nth xs 0))))";
	let output = mata(["script", "run", "--expression", script, &a, &b]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "true\nfalse\n");

	let direct = mata(["nfa", "union-nondeterministic", &a, &b, &a]);
	assert_eq!(status(&direct), 0, "{}", stderr(&direct));
	let back = mata_with_stdin(["nfa", "in-language", "-", "b b"], &stdout(&direct));
	assert_eq!(stdout(&back), "true\n");
}

#[test]
fn inputs_a_script_does_not_declare_are_errors() {
	let workspace = Workspace::new("extra-inputs");
	let a = workspace.file("a.mata", NFA);
	let script = "(declare-input lhs Nfa)\n(print (nfa:number-of-states lhs))";
	let extra = mata(["script", "run", "--expression", script, &a, &a]);
	assert_eq!(status(&extra), 2);
	assert_eq!(
		stderr(&extra),
		"mata: 2 positional inputs given, but the script takes 1\n"
	);
	let named = format!("other={a}");
	let unknown = mata([
		"script",
		"run",
		"--expression",
		script,
		&a,
		"--input",
		&named,
	]);
	assert_eq!(status(&unknown), 2);
	assert_eq!(
		stderr(&unknown),
		"mata: --input other: the script declares no input 'other'\n"
	);
}

#[test]
fn command_line_paths_are_relative_to_the_current_directory_and_script_paths_to_the_script() {
	let workspace = Workspace::new("paths");
	std::fs::create_dir_all(workspace.path.join("scripts")).expect("a directory");
	workspace.file("input.mata", NFA);
	workspace.file("scripts/local.mata", OTHER_NFA);
	let script = workspace.file(
		"scripts/paths.matasc",
		"(declare-input given Nfa)\n\
		 (print (nfa:number-of-states given))\n\
		 (print (nfa:number-of-states (nfa:load \"local.mata\")))\n",
	);
	let output = Command::new(env!("CARGO_BIN_EXE_mata"))
		.args(["script", "run", &script, "input.mata"])
		.current_dir(&workspace.path)
		.output()
		.expect("the mata binary runs");
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "2\n1\n");
}

#[test]
fn hints_select_the_algorithm_and_wrong_hints_are_rejected_before_running() {
	let workspace = Workspace::new("hints");
	let a = workspace.file("a.mata", NFA);
	let b = workspace.file("b.mata", OTHER_NFA);
	let script = "(declare-input a Nfa)\n(declare-input b Nfa)\n\
	              (check \"naive\" (nfa:included? a b :algorithm \"naive\"))\n\
	              (set-option :default (nfa:included? :algorithm \"antichains\"))\n\
	              (check \"antichains\" (nfa:included? a a))";
	let output = mata(["script", "run", "--expression", script, &a, &b]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "naive: false\nantichains: true\n");

	let unknown = mata([
		"script",
		"check",
		"--expression",
		"(nfa:trim (nfa:create-empty-string-nfa) :algorithm \"x\")",
	]);
	assert_eq!(status(&unknown), 2);
	assert!(
		stderr(&unknown).contains("operation nfa:trim takes no hints"),
		"{}",
		stderr(&unknown)
	);
	let value = mata(["nfa", "included", &a, &b, "--hint", "algorithm=fast"]);
	assert_eq!(status(&value), 2);
	assert_eq!(
		stderr(&value),
		"mata: hint :algorithm of nfa:included? is one of \"antichains\", \"naive\", not \"fast\"\n"
	);
	let direct = mata(["nfa", "included", &a, &a, "--hint", "algorithm=naive"]);
	assert_eq!((status(&direct), stdout(&direct)), (0, "true\n".to_owned()));
}

#[test]
fn minimize_without_a_hint_normalizes_a_nondeterministic_automaton() {
	let workspace = Workspace::new("minimize-hints");
	let nfa = workspace.file("nondeterministic.mata", NONDETERMINISTIC_NFA);

	let script = "(declare-input a Nfa)\n\
	              (print (nfa:in-language? (nfa:minimize a) (word \"a\")))\n\
	              (print (nfa:in-language? (nfa:minimize a) (word \"a\" \"a\")))\n\
	              (print (nfa:in-language? (nfa:minimize a) (word \"a\" \"a\" \"a\")))";
	let output = mata(["script", "run", "--expression", script, &nfa]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "true\ntrue\nfalse\n");

	let direct = mata(["nfa", "minimize", &nfa]);
	assert_eq!(status(&direct), 0, "{}", stderr(&direct));
	let transitions = stdout(&direct)
		.lines()
		.filter(|line| line.starts_with('q'))
		.count();
	assert_eq!(transitions, 2, "{}", stdout(&direct));
}

#[test]
fn output_is_written_as_it_is_printed() {
	let mut child = Command::new(env!("CARGO_BIN_EXE_mata"))
		.args(["script", "repl"])
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.expect("the mata binary runs");
	let mut stdin = child.stdin.take().expect("a piped standard input");
	stdin
		.write_all(b"(echo \"first\")\n")
		.expect("the form is written");
	let mut stdout = std::io::BufReader::new(child.stdout.take().expect("a piped standard output"));
	let mut line = String::new();
	// The session is still open, so the line arrives only if it was flushed when it was printed.
	std::io::BufRead::read_line(&mut stdout, &mut line).expect("a line");
	assert_eq!(line, "first\n");
	drop(stdin);
	assert!(child.wait().expect("the session ends").success());
}

#[test]
fn records_have_unique_labels() {
	let output = mata([
		"script",
		"run",
		"--expression",
		"(check \"verdict\" true)\n(check \"verdict\" false)",
	]);
	assert_eq!(status(&output), 2);
	assert_eq!(stdout(&output), "verdict: true\n");
	assert_eq!(
		stderr(&output),
		"mata: the record label 'verdict' is already printed; give each record its own label at 2:1\n"
	);
}

#[test]
fn names_of_operations_and_of_the_language_cannot_be_defined() {
	for (script, message) in [
		("(define nfa:later 1)", "'nfa:later' is reserved"),
		("(define list 1)", "'list' is reserved"),
		("(define (f if) 1)", "'if' is reserved"),
		("(let ((nfa:x 1)) 2)", "'nfa:x' is reserved"),
	] {
		let output = mata(["script", "check", "--expression", script]);
		assert_eq!(status(&output), 2, "{script}");
		assert!(
			stderr(&output).contains(message),
			"{script}: {}",
			stderr(&output)
		);
	}
}

#[test]
fn parameters_are_typed_and_have_defaults() {
	let script = "(declare-param count Int 3)\n(declare-param name String)\n\
	              (echo (concat name \"=\" (to-string (+ count (string->int \"1\")))))";
	let given = mata([
		"script",
		"run",
		"--expression",
		script,
		"--param",
		"count=5",
		"--param",
		"name=size",
	]);
	assert_eq!((status(&given), stdout(&given)), (0, "size=6\n".to_owned()));
	let defaulted = mata(["script", "run", "--expression", script, "--param", "name=n"]);
	assert_eq!(stdout(&defaulted), "n=4\n");
	let wrong = mata([
		"script",
		"run",
		"--expression",
		script,
		"--param",
		"count=five",
		"--param",
		"name=n",
	]);
	assert_eq!(status(&wrong), 2);
	assert!(
		stderr(&wrong).contains("--param count: 'five' is not an Int"),
		"{}",
		stderr(&wrong)
	);
	let missing = mata(["script", "run", "--expression", script]);
	assert_eq!(status(&missing), 2);
	assert!(
		stderr(&missing).contains("no value for parameter 'name'"),
		"{}",
		stderr(&missing)
	);
}

#[test]
fn options_and_information_are_values() {
	let output = mata([
		"script",
		"run",
		"--expression",
		"(set-info :name \"demo\")\n(print (get-option :alphabet))\n(print (get-info :name))",
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "on-the-fly\ndemo\n");
}

#[test]
fn an_executable_script_starts_with_a_shebang_line() {
	let workspace = Workspace::new("shebang");
	let script = workspace.file(
		"run.matasc",
		"#!/usr/bin/env -S mata script run\n(print (+ 1 1))\n",
	);
	let output = mata(["script", "run", &script]);
	assert_eq!((status(&output), stdout(&output)), (0, "2\n".to_owned()));
}

#[test]
fn standard_input_can_hold_an_input_or_a_script_to_check() {
	let output = mata_with_stdin(
		[
			"script",
			"run",
			"--expression",
			"(declare-input a Nfa)\n(print (nfa:number-of-states a))",
			"-",
		],
		NFA,
	);
	assert_eq!((status(&output), stdout(&output)), (0, "2\n".to_owned()));
	let checked = mata_with_stdin(
		["script", "check", "-"],
		"(mata-script \"0.1.0\")\n(print 1)\n",
	);
	assert_eq!(status(&checked), 0, "{}", stderr(&checked));
	assert_eq!(stdout(&checked), "checked: <stdin>\n");
}

#[test]
fn a_direct_query_may_leave_out_its_question_mark_and_takes_typed_operands() {
	let workspace = Workspace::new("direct-operands");
	let nfa = workspace.file("a.mata", NFA);
	let empty = mata(["nfa", "language-empty", &nfa]);
	assert_eq!((status(&empty), stdout(&empty)), (1, "false\n".to_owned()));
	let member = mata(["nfa", "in-language", &nfa, "a"]);
	assert_eq!((status(&member), stdout(&member)), (0, "true\n".to_owned()));
	let words = mata(["nfa", "get-words", &nfa, "3"]);
	assert_eq!((status(&words), stdout(&words)), (0, "a\n".to_owned()));
	let regex = mata(["nfa", "create-from-regex", "ab"]);
	assert_eq!(status(&regex), 0, "{}", stderr(&regex));
	let count = mata_with_stdin(["nfa", "number-of-states", "-"], &stdout(&regex));
	assert_eq!(stdout(&count), "3\n");
}

#[test]
fn a_file_with_several_automata_gives_one_operand_each() {
	let workspace = Workspace::new("sections");
	let both = workspace.file("both.mata", &format!("{NFA}\n{OTHER_NFA}"));
	let direct = mata(["nfa", "intersection-empty", &both]);
	assert_eq!((status(&direct), stdout(&direct)), (0, "true\n".to_owned()));
	let script =
		"(declare-input lhs Nfa)\n(declare-input rhs Nfa)\n(print (nfa:included? lhs rhs))";
	let run = mata(["script", "run", "--expression", script, &both]);
	assert_eq!((status(&run), stdout(&run)), (0, "false\n".to_owned()));
	let left_over = mata([
		"script",
		"run",
		"--expression",
		"(declare-input lhs Nfa)\n(print 1)",
		&both,
	]);
	assert_eq!(status(&left_over), 2);
}

#[test]
fn time_operations_records_every_library_call_and_the_loading() {
	let workspace = Workspace::new("time-operations");
	let nfa = workspace.file("a.mata", NFA);
	let output = mata([
		"script",
		"run",
		"--expression",
		"(set-option :time-operations true)\n(declare-input a Nfa)\n(nfa:trim (nfa:trim a))",
		&nfa,
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let text = stdout(&output);
	let labels: Vec<&str> = text
		.lines()
		.map(|line| line.split_once(": ").expect("a record").0)
		.collect();
	assert_eq!(labels, ["parsing", "nfa:trim", "nfa:trim#2"]);
}

#[test]
fn a_bytes_alphabet_applies_to_the_declared_inputs() {
	let workspace = Workspace::new("bytes-inputs");
	let nfa = workspace.file("a.mata", NFA);
	let output = mata([
		"script",
		"run",
		"--expression",
		"(set-option :alphabet \"bytes\")\n(declare-input a Nfa)\n(print (nfa:in-language? a (word \"a\")))",
		&nfa,
	]);
	assert_eq!((status(&output), stdout(&output)), (0, "true\n".to_owned()));
}

#[test]
fn a_runtime_error_names_the_place_of_its_form() {
	let output = mata([
		"script",
		"run",
		"--expression",
		"(print 1)\n(print (list:nth (list 1) 4))",
	]);
	assert_eq!(status(&output), 2);
	assert_eq!(stdout(&output), "1\n");
	assert_eq!(
		stderr(&output),
		"mata: list:nth index out of bounds at 2:8\n"
	);
}

#[test]
fn the_repl_reads_utf8_shows_automata_by_size_and_exits_two_after_an_error() {
	let output = mata_with_stdin(
		["script", "repl"],
		"(echo \"ε-přechod\")\n(nfa:create-from-regex \"ab\")\n(nope 1)\n(print 2)\n",
	);
	assert_eq!(status(&output), 2);
	assert_eq!(
		stdout(&output),
		"ε-přechod\nε-přechod\n#<Nfa with 3 states and 2 transitions>\n2\n2\n"
	);
	assert_eq!(stderr(&output), "mata: unknown name 'nope' at 1:1\n");
}

#[test]
fn the_repl_reports_definitions_nested_past_the_limit_and_reads_on() {
	// The depth error of a form was placed at the end of the input, which marks an error as
	// incomplete, so the REPL kept waiting for more and swallowed the commands after it.
	let mut nested = "(define (f) 1)".to_owned();
	for _ in 0..1000 {
		nested = format!("(define (f) {nested} 1)");
	}
	let output = mata_with_stdin(["script", "repl"], &format!("{nested}\n(print 2)\n"));
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("forms nest deeper than 1000"),
		"{}",
		stderr(&output)
	);
	assert!(stdout(&output).contains('2'), "{}", stdout(&output));
}

#[test]
fn convert_refuses_two_inputs_that_would_overwrite_one_file() {
	let workspace = Workspace::new("convert-collision");
	std::fs::create_dir_all(workspace.path.join("one")).expect("a directory");
	std::fs::create_dir_all(workspace.path.join("two")).expect("a directory");
	std::fs::create_dir_all(workspace.path.join("out")).expect("a directory");
	let first = workspace.file("one/x.mata", NFA);
	let second = workspace.file("two/x.mata", NFA);
	let output = mata([
		"convert",
		&first,
		&second,
		"--output",
		&workspace.join("out"),
	]);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("would both be written to 'x.dot'"),
		"{}",
		stderr(&output)
	);
	assert!(
		std::fs::read_dir(workspace.path.join("out"))
			.expect("the directory")
			.next()
			.is_none()
	);
}

#[test]
fn print_to_dot_labels_transitions_with_symbol_names() {
	let workspace = Workspace::new("print-dot");
	let nfa = workspace.file("a.mata", NFA);
	let output = mata(["nfa", "print-to-dot", &nfa]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert!(
		stdout(&output).contains("0 -> 1 [label=\"a\"];"),
		"{}",
		stdout(&output)
	);
}

#[test]
fn print_to_regex_writes_the_language_with_symbol_names() {
	let workspace = Workspace::new("print-regex");
	let nfa = workspace.file("a.mata", NFA);
	let output = mata(["nfa", "print-to-regex", &nfa]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "a\n");

	for mode in ["fast", "readable"] {
		let hint = format!("mode={mode}");
		let output = mata(["nfa", "print-to-regex", &nfa, "--hint", &hint]);
		assert_eq!(status(&output), 0, "{}", stderr(&output));
		assert_eq!(stdout(&output), "a\n");
	}
}

#[test]
fn a_wrong_regex_mode_hint_is_rejected() {
	let workspace = Workspace::new("print-regex-hint");
	let nfa = workspace.file("a.mata", NFA);
	let output = mata(["nfa", "print-to-regex", &nfa, "--hint", "mode=slow"]);
	assert_eq!(status(&output), 2);
	assert_eq!(
		stderr(&output),
		"mata: hint :mode of nfa:print-to-regex is one of \"fast\", \"readable\", not \"slow\"\n"
	);
}

#[test]
fn a_script_prints_a_regex_in_each_mode() {
	let script = "(declare-input a Nfa)\n\
	              (print (nfa:print-to-regex a))\n\
	              (print (nfa:print-to-regex a :mode \"readable\"))";
	let workspace = Workspace::new("script-regex");
	let nfa = workspace.file("a.mata", NFA);
	let output = run_script(script, true, &[&nfa]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "a\na\n");
}

#[test]
fn the_header_selects_the_language_version_requires_features_and_sets_the_profile() {
	let ok = mata([
		"script",
		"run",
		"--expression",
		"(mata-script \"0.1.4\" :requires (hints loops-and-recursion optimizer trace))\n(print 1)",
	]);
	assert_eq!((status(&ok), stdout(&ok)), (0, "1\n".to_owned()));
	let core = mata([
		"script",
		"run",
		"--expression",
		"(mata-script \"0.1.4\" :requires (hints) :profile core)\n(print 1)",
	]);
	assert_eq!((status(&core), stdout(&core)), (0, "1\n".to_owned()));
	for (script, message) in [
		(
			"(mata-script \"0.2.0\") (this is not (parsed",
			"the script needs Mata Script 0.2.0; this mata runs Mata Script 0.1.x",
		),
		(
			"(mata-script \"1.0.0\")",
			"the script needs Mata Script 1.0.0",
		),
		(
			"(mata-script \"0.1\")",
			"invalid language version '0.1'; expected MAJOR.MINOR.PATCH",
		),
		(
			"(mata-script \"0.1.0\" :requires (teleport))",
			"unknown feature 'teleport'",
		),
		(
			"(print 1)\n(mata-script \"0.1.0\")",
			"mata-script must be the first form",
		),
		(
			"(mata-script \"0.1.0\" :profile core)\n(print ((lambda (x) x) 1))",
			"a portable core script cannot use a lambda",
		),
	] {
		let output = mata(["script", "run", "--expression", script]);
		assert_eq!(status(&output), 2, "{script}");
		assert!(stdout(&output).is_empty(), "{script}: {}", stdout(&output));
		assert!(
			stderr(&output).contains(message),
			"{script}: {}",
			stderr(&output)
		);
	}
}

#[test]
fn information_keys_are_known_or_start_with_x() {
	let ok = mata([
		"script",
		"check",
		"--expression",
		"(mata-script \"0.1.0\")\n(set-info :name \"n\")\n(set-info :expects true)\n(set-info :x-anything 3)",
	]);
	assert_eq!(status(&ok), 0, "{}", stderr(&ok));
	for (script, message) in [
		("(set-info :nme \"n\")", "unknown info key ':nme'"),
		(
			"(set-info :expects \"yes\")",
			"info :expects must be a Bool, found String",
		),
		(
			"(set-info :profile \"core\")",
			"the profile is set in the header",
		),
	] {
		let output = mata(["script", "check", "--expression", script]);
		assert_eq!(status(&output), 2, "{script}");
		assert!(
			stderr(&output).contains(message),
			"{script}: {}",
			stderr(&output)
		);
	}
}

#[test]
fn check_warns_about_a_script_without_a_header() {
	let output = mata(["script", "check", "--expression", "(print 1)"]);
	assert_eq!(status(&output), 0);
	assert_eq!(
		stderr(&output),
		"termination: guaranteed\nno (mata-script \"0.1.0\") header; the script is read as the version of this mata\n"
	);
}

#[test]
fn version_names_the_command_the_language_and_the_library() {
	let output = mata(["version"]);
	assert_eq!(status(&output), 0);
	let text = stdout(&output);
	let lines: Vec<&str> = text.lines().collect();
	assert_eq!(lines.len(), 3, "{text}");
	assert!(lines[0].starts_with("mata "), "{text}");
	assert_eq!(lines[1], "Mata Script 0.1.0");
	assert!(lines[2].starts_with("libmata "), "{text}");
}

#[test]
fn an_operation_passed_as_a_value_is_a_function() {
	let workspace = Workspace::new("operation-value");
	let a = workspace.file("a.mata", NFA);
	let output = mata([
		"script",
		"run",
		"--expression",
		"(mata-script \"0.1.0\")\n(declare-inputs automata (List Nfa))\n\
		 (print (nfa:number-of-states (list:reduce nfa:intersection automata)))",
		&a,
		&a,
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "2\n");
}

// Review of #1039: script check options
#[test]
fn script_check_takes_short_options_and_a_separator() {
	let output = mata([
		"script",
		"check",
		"-e",
		"(mata-script \"0.1.0\")\n(print 1)",
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert!(
		stdout(&output).starts_with("checked: <expression>"),
		"{}",
		stdout(&output)
	);
	let output = mata(["script", "check", "-h"]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert!(
		stdout(&output).contains("Usage: mata script check"),
		"{}",
		stdout(&output)
	);
	let workspace = Workspace::new("check-separator");
	let script = workspace.file("-s.matasc", "(mata-script \"0.1.0\")\n(print 1)\n");
	let output = mata(["script", "check", "--", &script]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let output = mata(["script", "check", "-x"]);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("unexpected argument '-x'"),
		"{}",
		stderr(&output)
	);
}

// Review of #1039: parser incompleteness, header versions, REPL exit and output

#[test]
fn the_repl_reads_a_form_that_goes_on_over_several_lines() {
	let output = mata_with_stdin(
		["script", "repl"],
		"(let ((x 1)\n  ) x)\n\
		 (cond ((= 1 1) 2)\n  (else 3))\n\
		 (nfa:literal :initial (q0) :final (q1) :transitions ((q0 a q1)\n  ))\n\
		 \"a\nb\"\n\
		 (define (g a\n  b) b)\n\
		 (g 1 4)\n",
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(
		stdout(&output),
		"1\n2\n#<Nfa with 2 states and 1 transitions>\na\nb\n4\n"
	);
}

#[test]
fn a_broken_form_is_reported_at_its_place_and_the_repl_reads_on() {
	let output = mata_with_stdin(["script", "repl"], "(define (f x))\n(+ 1 2)\n");
	assert_eq!(status(&output), 2);
	assert_eq!(stdout(&output), "3\n");
	assert_eq!(stderr(&output), "mata: expected function body at 1:14\n");
	let output = mata(["script", "run", "--expression", "(define (f x))\n\n"]);
	assert_eq!(status(&output), 2);
	assert_eq!(stderr(&output), "mata: expected function body at 1:14\n");
}

#[test]
fn a_local_definition_keeps_its_sort() {
	let output = mata([
		"script",
		"run",
		"--no-check",
		"--expression",
		"(define (f) (define x Nfa 1) x)\n(print (f))",
	]);
	assert_eq!(status(&output), 2);
	assert!(stdout(&output).is_empty(), "{}", stdout(&output));
	assert!(
		stderr(&output).contains("expected Nfa, found Int"),
		"{}",
		stderr(&output)
	);
	let output = mata([
		"script",
		"check",
		"--expression",
		"(define (f) (define x (List Nfaa) (list 1)) x)",
	]);
	assert_eq!(status(&output), 2);
	assert_eq!(
		stderr(&output),
		"mata: unknown sort '(List Nfaa)' at 1:13\n"
	);
}

#[test]
fn every_header_has_its_version_checked() {
	for script in [
		"(;\n mata-script \"9.0.0\")\n(print 1)",
		"(mata-script ; the version\n \"9.0.0\")\n(print @)",
	] {
		let output = mata(["script", "run", "--expression", script]);
		assert_eq!(status(&output), 2, "{script}");
		assert!(stdout(&output).is_empty(), "{script}: {}", stdout(&output));
		assert!(
			stderr(&output).contains("the script needs Mata Script 9.0.0"),
			"{script}: {}",
			stderr(&output)
		);
	}
	let output = mata([
		"script",
		"run",
		"--expression",
		"(mata-script ; the version\n \"0.1.0\")\n(print 1)",
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "1\n");
	let output = mata_with_stdin(["script", "repl"], "(mata-script \"9.0.0\")\n");
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("the script needs Mata Script 9.0.0"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn exit_ends_the_repl_session() {
	let output = mata_with_stdin(["script", "repl"], "(+ 1 1)\n(exit) (+ 2 2)\n(+ 3 3)\n");
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "2\n");
}

#[test]
fn the_repl_writes_its_output_file_as_it_prints() {
	let workspace = Workspace::new("repl-output");
	let path = workspace.join("out.txt");
	let mut child = Command::new(env!("CARGO_BIN_EXE_mata"))
		.args(["script", "repl", "--output", &path])
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.expect("the mata binary runs");
	let mut stdin = child.stdin.take().expect("a piped standard input");
	// The error of the second form shows that the first one has run.
	stdin
		.write_all(b"(+ 1 1)\n(undefined)\n")
		.expect("the forms are written");
	let mut stderr = std::io::BufReader::new(child.stderr.take().expect("a piped standard error"));
	let mut line = String::new();
	std::io::BufRead::read_line(&mut stderr, &mut line).expect("a line");
	assert!(line.starts_with("mata: "), "{line}");
	assert_eq!(workspace.read("out.txt"), "2\n");
	drop(stdin);
	assert_eq!(child.wait().expect("the session ends").code(), Some(2));
}

#[test]
fn the_output_cannot_be_an_input() {
	let workspace = Workspace::new("output-input");
	let a = workspace.file("a.mata", NFA);
	for arguments in [vec!["a.mata"], vec!["--input", "a=./a.mata"]] {
		let output = Command::new(env!("CARGO_BIN_EXE_mata"))
			.current_dir(&workspace.path)
			.args([
				"script",
				"run",
				"--expression",
				"(declare-input a Nfa)\n(print (nfa:number-of-states a))",
				"--output",
				&a,
			])
			.args(&arguments)
			.output()
			.expect("the mata binary runs");
		assert_eq!(status(&output), 2, "{arguments:?}");
		assert!(
			stderr(&output).contains("is the input"),
			"{arguments:?}: {}",
			stderr(&output)
		);
		assert_eq!(workspace.read("a.mata"), NFA, "{arguments:?}");
	}
}

// Review of #1039: checker

#[test]
fn the_check_drops_the_definitions_of_a_popped_scope() {
	let redefined = mata([
		"script",
		"run",
		"--expression",
		"(push) (define x 1) (pop) (define x 2) (print x)",
	]);
	assert_eq!(status(&redefined), 0, "{}", stderr(&redefined));
	assert_eq!(stdout(&redefined), "2\n");
	let dropped = mata([
		"script",
		"check",
		"--expression",
		"(push) (define x 1) (pop) (print x)",
	]);
	assert_eq!(status(&dropped), 2);
	assert!(
		stderr(&dropped).contains("unknown name 'x'"),
		"{}",
		stderr(&dropped)
	);
}

#[test]
fn the_check_compares_a_define_annotation_with_the_value() {
	let wrong = mata([
		"script",
		"run",
		"--expression",
		"(print 1) (define x Nfa 2)",
	]);
	assert_eq!(status(&wrong), 2);
	assert!(stdout(&wrong).is_empty(), "{}", stdout(&wrong));
	assert!(
		stderr(&wrong).contains("expected Nfa, found Int"),
		"{}",
		stderr(&wrong)
	);
	// An annotation narrows a value that may hold the sort, as `as` does.
	let narrowed = mata([
		"script",
		"check",
		"--expression",
		"(declare-input a Automaton) (define b Nfa a) (print (nfa:determinize b))",
	]);
	assert_eq!(status(&narrowed), 0, "{}", stderr(&narrowed));
}

#[test]
fn a_declare_input_takes_one_automaton_so_a_list_sort_is_an_error() {
	let output = mata([
		"script",
		"check",
		"--expression",
		"(declare-input x (List Nfa)) (print (list:length x))",
	]);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("a declared input must be Nfa, Nft, or Automaton"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn only_the_function_a_list_function_applies_keeps_the_termination_guarantee() {
	let termination = |script: &str| {
		let output = mata(["script", "check", "--expression", script]);
		assert_eq!(status(&output), 0, "{script}: {}", stderr(&output));
		stderr(&output)
			.lines()
			.next()
			.unwrap_or_default()
			.to_owned()
	};
	assert_eq!(
		termination("(print (list:fold (lambda (a x) (+ a x)) 0 (list:range 0 3)))"),
		"termination: guaranteed"
	);
	assert_eq!(
		termination("(define g (lambda (acc x) (acc acc x))) (list:fold g g (list:range 0 1))"),
		"termination: not-guaranteed"
	);
	assert_eq!(
		termination("(define f (lambda (x) x)) (print (-> f (list:fold f (list 1))))"),
		"termination: not-guaranteed"
	);
}

#[test]
fn the_portable_core_rejects_forms_and_sorts_outside_of_it() {
	let core = "(mata-script \"0.1.0\" :profile core)\n";
	for (script, message) in [
		("(print (if true 1 2))", "'if' is not in the portable core"),
		(
			"(print (cond (true 1) (else 2)))",
			"'cond' is not in the portable core",
		),
		("(print (do 1 2))", "'do' is not in the portable core"),
		(
			"(print (get-option :alphabet))",
			"'get-option' is not in the portable core",
		),
		("(push)", "'push' is not in the portable core"),
		(
			"(declare-input t Automaton)\n(print t)",
			"sort 'Automaton' is not in the portable core",
		),
		(
			"(set-option :optimize true)",
			"the option ':optimize' is not in the portable core",
		),
		(
			"(define (f x) x)\n(print (f 1))",
			"a portable core script cannot define a function",
		),
	] {
		let output = mata([
			"script",
			"check",
			"--expression",
			&format!("{core}{script}"),
		]);
		assert_eq!(status(&output), 2, "{script}");
		assert!(
			stderr(&output).contains(message),
			"{script}: {}",
			stderr(&output)
		);
	}
	let within = mata([
		"script",
		"check",
		"--expression",
		&format!(
			"{core}(declare-inputs xs (List Nfa))\n\
			 (define m (-> (list:nth xs 0) nfa:determinize nfa:minimize))\n\
			 (let ((a 1)) (print a))\n(check (time \"t\" (nfa:universal? m)))"
		),
	]);
	assert_eq!(status(&within), 0, "{}", stderr(&within));
}

#[test]
fn the_portable_core_admits_a_transducer_benchmark_script() {
	let workspace = Workspace::new("core-transducers");
	let script = workspace.file(
		"compose.matasc",
		"(mata-script \"0.1.0\" :profile core :requires (transducers))\n\
		 (set-option :time-repeat \"auto\")\n\
		 (set-option :time-operations false)\n\
		 (declare-param kind String \"compose\")\n\
		 (declare-input lhs Nft)\n\
		 (declare-input rhs Nft)\n\
		 (define result (time \"operation\" (nft:compose lhs rhs)))\n\
		 (check \"result\" (nft:language-empty? result))\n\
		 (echo (concat kind \" states: \" (to-string (nft:number-of-states result))))\n\
		 (define words (nft:to-nfa (nft:project-to lhs (list 0))))\n\
		 (define image (-> rhs nft:invert-levels (nft:apply words) nft:trim))\n\
		 (check \"image\" (nft:language-empty? image))\n\
		 (define both (nft:union-nondeterministic (nft:concatenate lhs rhs) (nft:invert-levels lhs)))\n\
		 (check \"small\" (< (- (nft:number-of-transitions both) 1) (+ (nfa:number-of-states (nfa:trim words)) 100)))\n\
		 (check \"range\" (< 0 (nft:number-of-states (nft:project-out lhs (list 1)))))\n\
		 (check \"transitions\" (not (= (nfa:number-of-transitions words) 0)))\n",
	);
	let nft = workspace.file("t.mata", NFT);
	let checked = mata(["script", "check", &script]);
	assert_eq!(status(&checked), 0, "{}", stderr(&checked));
	assert!(
		stderr(&checked).contains("termination: guaranteed"),
		"{}",
		stderr(&checked)
	);
	let output = mata(["script", "run", "--param=kind=pair", &script, &nft, &nft]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let text = stdout(&output);
	let lines: Vec<&str> = text.lines().collect();
	assert_eq!(lines.len(), 7, "{text}");
	timing_record(lines[0], "operation", 9);
	assert_eq!(
		lines[1..],
		[
			"result: false",
			"pair states: 1",
			"image: false",
			"small: true",
			"range: true",
			"transitions: true"
		],
		"{text}"
	);
}

#[test]
fn a_script_without_declarations_reads_a_named_input_as_a_dollar_name() {
	let workspace = Workspace::new("named-undeclared");
	let a = workspace.file("a.mata", NFA);
	let named = format!("spec={a}");
	let output = mata([
		"script",
		"run",
		"--expression",
		"(print $spec)",
		"--input",
		&named,
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), format!("{a}\n"));
	// `declare-inputs` takes only positional inputs.
	let variadic = format!("xs={a}");
	let output = mata([
		"script",
		"run",
		"--expression",
		"(declare-inputs xs (List Nfa)) (print 1)",
		"--input",
		&variadic,
	]);
	assert_eq!(status(&output), 2);
	assert_eq!(
		stderr(&output),
		"mata: --input xs: the script declares no input 'xs'\n"
	);
}

#[test]
fn the_check_follows_sorts_through_a_pipeline() {
	let output = mata(["script", "run", "--expression", "(print 1) (-> 2 nfa:trim)"]);
	assert_eq!(status(&output), 2);
	assert!(stdout(&output).is_empty(), "{}", stdout(&output));
	assert!(
		stderr(&output).contains("argument 1 of 'nfa:trim' must be Nfa, found Int"),
		"{}",
		stderr(&output)
	);
	let result = mata([
		"script",
		"check",
		"--expression",
		"(print (nfa:determinize (-> 2 (+ 1))))",
	]);
	assert_eq!(status(&result), 2);
	assert!(
		stderr(&result).contains("argument 1 of 'nfa:determinize' must be Nfa, found Int"),
		"{}",
		stderr(&result)
	);
}

#[test]
fn the_elements_of_a_generic_list_result_fit_any_list() {
	let output = mata([
		"script",
		"run",
		"--expression",
		"(print (nfa:encode-word (list:take (list \"a\") 1)))",
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "a\n");
}

#[test]
fn parameter_values_are_checked_before_any_input_is_loaded() {
	let script = "(declare-input a Nfa) (declare-param n Int) (print n)";
	let bad = mata([
		"script",
		"run",
		"--expression",
		script,
		"missing.mata",
		"--param",
		"n=five",
	]);
	assert_eq!(status(&bad), 2);
	assert!(
		stderr(&bad).contains("--param n: 'five' is not an Int"),
		"{}",
		stderr(&bad)
	);
	let missing = mata(["script", "run", "--expression", script, "missing.mata"]);
	assert_eq!(status(&missing), 2);
	assert!(
		stderr(&missing).contains("no value for parameter 'n'"),
		"{}",
		stderr(&missing)
	);
}

// Review of #1039: DOT reader and writer

fn dot_to_mata(dot: &str) -> Output {
	mata_with_stdin(["convert", "--from", "dot", "--to", "mata", "-"], dot)
}

#[test]
fn a_dot_state_number_beyond_the_states_drawn_is_an_error() {
	for state in ["4294967295", "4000000000"] {
		let output = dot_to_mata(&format!("digraph finiteAutomaton {{\n{state};\n}}\n"));
		assert_eq!(status(&output), 2, "{}", stderr(&output));
		assert!(
			stderr(&output).contains("states are numbered from 0 without a gap"),
			"{}",
			stderr(&output)
		);
	}
}

#[test]
fn a_numbered_dot_label_reads_back_and_keeps_its_number_from_names() {
	let workspace = Workspace::new("dot-numbers");
	let nfa = workspace.file(
		"a.mata",
		"@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q1\nq0 a q1\nq1 3 q0\n",
	);
	let mata_text = stdout(&mata(["convert", "--to", "mata", &nfa]));
	let dot = stdout(&mata(["convert", &nfa]));
	assert!(dot.contains("[label=\"3\"]"), "{dot}");
	let back = dot_to_mata(&dot);
	assert_eq!(status(&back), 0, "{}", stderr(&back));
	assert_eq!(stdout(&back), mata_text);

	let later_number = dot_to_mata(
		"digraph finiteAutomaton {\n0 -> 1 [label=\"a\"];\n1 -> 0 [label=\"0\"];\ni0 -> 0;\n}\n",
	);
	assert_eq!(status(&later_number), 0, "{}", stderr(&later_number));
	let text = stdout(&later_number);
	assert!(
		text.contains("q0 a q1\n") && text.contains("q1 0 q0\n"),
		"{text}"
	);
}

#[test]
fn a_dot_input_holds_one_graph() {
	let workspace = Workspace::new("dot-graphs");
	let nfa = workspace.file("a.mata", NFA);
	let two = stdout(&mata(["convert", &nfa, &nfa]));
	let output = dot_to_mata(&two);
	assert_eq!(status(&output), 2, "{}", stderr(&output));
	assert!(
		stderr(&output).contains("an input holds one graph"),
		"{}",
		stderr(&output)
	);
	let unclosed = dot_to_mata("digraph finiteAutomaton {\n0;\n");
	assert_eq!(status(&unclosed), 2, "{}", stderr(&unclosed));
}

#[test]
fn a_dot_round_trip_keeps_the_level_count_of_a_transducer() {
	let workspace = Workspace::new("dot-levels");
	for (name, nft) in [
		(
			"word.mata",
			"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q0\n%Levels q0:0\n%LevelsNum 2\n",
		),
		(
			"empty.mata",
			"@NFT-explicit\n%Alphabet-auto\n%LevelsNum 2\n",
		),
	] {
		let path = workspace.file(name, nft);
		let dot = stdout(&mata(["convert", &path]));
		assert!(dot.contains("num_of_levels=2;"), "{dot}");
		let back = dot_to_mata(&dot);
		assert_eq!(status(&back), 0, "{}", stderr(&back));
		assert_eq!(stdout(&back), nft);
	}
}

#[test]
fn dot_labels_keep_names_with_commas_brackets_and_angles() {
	let workspace = Workspace::new("dot-names");
	let nfa = workspace.file(
		"a.mata",
		"@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q1\nq0 a,b q1\nq0 [a-c] q1\nq0 <5> q1\n\
		 q0 \"a\\\\b\" q1\nq0 \"\\\\\\\\\" q1\nq0 \"\\\\\\\"\" q1\n",
	);
	let mata_text = stdout(&mata(["convert", "--to", "mata", &nfa]));
	let back = dot_to_mata(&stdout(&mata(["convert", &nfa])));
	assert_eq!(status(&back), 0, "{}", stderr(&back));
	assert_eq!(stdout(&back), mata_text);
}

#[test]
fn dot_attributes_are_read_by_name_not_by_their_text() {
	let output =
		dot_to_mata("digraph finiteAutomaton {\n0 [tooltip=\"doublecircle\"];\ni0 -> 0;\n}\n");
	assert_eq!(status(&output), 2, "{}", stdout(&output));
	assert!(
		stderr(&output).contains("unsupported node attribute 'tooltip=doublecircle'"),
		"{}",
		stderr(&output)
	);
	let colored = dot_to_mata("digraph finiteAutomaton {\n0 -> 0 [label=\"a\", color=red];\n}\n");
	assert_eq!(status(&colored), 2, "{}", stdout(&colored));
}

#[test]
fn a_dot_edge_without_a_label_is_symbol_zero() {
	let output =
		dot_to_mata("digraph finiteAutomaton {\n0 -> 1;\n1 -> 0 [label=\"a\"];\ni0 -> 0;\n}\n");
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let text = stdout(&output);
	assert!(
		text.contains("q0 0 q1\n") && text.contains("q1 a q0\n"),
		"{text}"
	);
	let empty = dot_to_mata("digraph finiteAutomaton {\n0 -> 1 [label=\"\"];\n}\n");
	assert_eq!(status(&empty), 2, "{}", stdout(&empty));
}

#[test]
fn a_dot_label_decodes_its_escapes() {
	let dot = "digraph finiteAutomaton {\nnode [shape=circle];\n0 -> 0 [label=\"a\\\"b\"];\n\
		node [shape=none, label=\"\"];\ni0 -> 0;\n}\n";
	let again = mata_with_stdin(["convert", "--from", "dot", "--to", "dot", "-"], dot);
	assert_eq!(status(&again), 0, "{}", stderr(&again));
	assert_eq!(stdout(&again), dot);
	let unknown = dot_to_mata("digraph finiteAutomaton {\n0 -> 0 [label=\"a\\nb\"];\n}\n");
	assert_eq!(status(&unknown), 2, "{}", stdout(&unknown));
	assert!(
		stderr(&unknown).contains("unsupported escape"),
		"{}",
		stderr(&unknown)
	);
}

// Review of #1039: operations and literals

#[test]
fn an_nfa_literal_reads_epsilon_as_an_epsilon_transition() {
	let output = mata([
		"script",
		"run",
		"--expression",
		"(define a (nfa:literal :initial (q0) :final (q1) :transitions ((q0 epsilon q1))))\n\
		 (print (nfa:in-language? a (word)))\n(print (nfa:in-language? a (word \"epsilon\")))",
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "true\nfalse\n");
}

#[test]
fn an_nft_literal_without_state_levels_has_its_states() {
	let output = mata([
		"script",
		"run",
		"--expression",
		"(print (nft:number-of-states (nft:literal :levels 1 :initial (q0) :final (q0))))\n\
		 (define t (nft:literal :levels 1 :initial (q0) :final (q1) :transitions ((q0 a q1))))\n\
		 (print (nft:in-language-by-levels? t (list (word \"a\"))))",
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "1\ntrue\n");
}

#[test]
fn nft_determinism_sees_dont_care_overlap_a_symbol() {
	let workspace = Workspace::new("nft-dont-care");
	let t = workspace.file(
		"t.mata",
		"@NFT-explicit\n%Alphabet-auto\n%LevelsNum 1\n%Initial q0\n%Final q1 q2\nq0 a q1\nq0 <dntcr> q2\n",
	);
	let output = mata([
		"script",
		"run",
		"--expression",
		&format!(
			"(define t (nft:load \"{t}\"))\n(print (nfa:deterministic? (nft:to-nfa t)))\n\
			 (print (nft:deterministic? t))"
		),
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "true\nfalse\n");
}

#[test]
fn a_single_word_nft_of_the_empty_word_relates_the_empty_word() {
	let output = mata([
		"script",
		"run",
		"--expression",
		"(define t (nft:create-single-word-nft (word)))\n\
		 (print (nft:in-language-by-levels? t (list (word))))\n\
		 (print (nft:in-language-by-levels? t (list (word \"a\"))))",
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "true\nfalse\n");
}

#[test]
fn a_witness_is_a_word_that_the_checker_types_as_one() {
	let script = "(define a (nfa:literal :initial (q0) :final (q1) :transitions ((q0 a q1) (q0 b q1))))\n\
		 (define b (nfa:literal :initial (q0) :final (q1) :transitions ((q0 a q1))))\n\
		 (print (witness (nfa:included? a b)))\n(print (witness (nfa:universal? b)))\n\
		 (print (witness (nfa:language-empty? a)))\n(print (witness (nfa:included? b a)))";
	let output = mata(["script", "run", "--expression", script]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "b\nε\na\nnone\n");
	let narrowed = format!("{script}\n(print (as (witness (nfa:included? a b)) Run))");
	let output = mata(["script", "check", "--expression", &narrowed]);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("expected Run, found (Option Word)"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn witnesses_are_kept_only_when_the_script_asks_for_them() {
	let output = mata([
		"script",
		"run",
		"--expression",
		"(define a (nfa:literal :initial (q0) :final (q1) :transitions ((q0 a q1) (q0 b q1))))\n\
		 (define b (nfa:literal :initial (q0) :final (q1) :transitions ((q0 a q1))))\n\
		 (print (nfa:included? a b))\n(print (get-witness))\n\
		 (set-option :produce-witnesses true)\n\
		 (print (nfa:included? a b))\n(print (get-witness))",
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "false\nnone\nfalse\nb\n");
}

// Review of #1039: engine

const BITS_A: &str = "@NFA-bits\n%Alphabet-auto\n%Initial q0\n%Final q1\nq0 (a0 & !a1) q1\n";
const BITS_B: &str = "@NFA-bits\n%Alphabet-auto\n%Initial q0\n%Final q1\nq0 (!a0 & a1) q1\n";

/// `mata script run` of `script` with `arguments` after it, checked or with `--no-check`.
fn run_script(script: &str, checked: bool, arguments: &[&str]) -> Output {
	let mut command = vec!["script", "run"];
	if !checked {
		command.push("--no-check");
	}
	command.extend(["--expression", script, "--"]);
	command.extend(arguments);
	mata(command)
}

#[test]
fn witness_takes_only_an_operation_that_stores_a_witness() {
	let workspace = Workspace::new("witness-operand");
	let a = workspace.file("a.mata", NFA);
	let script = "(declare-input a Nfa)\n(declare-input b Nfa)\n(print (nfa:included? a b))\n\
	              (print (witness (nfa:deterministic? a)))";
	for checked in [true, false] {
		let output = run_script(script, checked, &[&a, &a]);
		assert_eq!(status(&output), 2, "{}", stdout(&output));
		assert!(
			stderr(&output).contains("witness applies to an application of nfa:language-empty?"),
			"{}",
			stderr(&output)
		);
	}
}

#[test]
fn get_witness_answers_only_the_most_recent_decision() {
	let workspace = Workspace::new("stale-witness");
	let a = workspace.file("a.mata", NFA);
	let b = workspace.file("b.mata", &NFA.replace(" a ", " b "));
	let output = run_script(
		"(declare-input a Nfa)\n(declare-input b Nfa)\n(set-option :produce-witnesses true)\n\
		 (print (nfa:included? a b))\n(print (get-witness))\n(print (nfa:deterministic? a))\n(print (get-witness))",
		true,
		&[&a, &b],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "false\na\ntrue\nnone\n");
}

#[test]
fn the_bytes_alphabet_names_digits() {
	let output = run_script(
		"(set-option :alphabet \"bytes\")\n(print (word \"0\" \"a\"))",
		true,
		&[],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "0 a\n");
}

#[test]
fn bitvector_automata_of_different_files_share_their_minterms() {
	let workspace = Workspace::new("shared-minterms");
	let a = workspace.file("a.mata", BITS_A);
	let b = workspace.file("b.mata", BITS_B);
	let output = mata(["nfa", "intersection-empty?", &a, &b]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "true\n");
	for script in [
		"(declare-input a Nfa)\n(declare-input b Nfa)\n(print (nfa:intersection-empty? a b))",
		"(declare-inputs xs (List Nfa))\n\
		 (print (nfa:intersection-empty? (list:nth xs 0) (list:nth xs 1)))",
	] {
		let output = run_script(script, true, &[&a, &b]);
		assert_eq!(status(&output), 0, "{}", stderr(&output));
		assert_eq!(stdout(&output), "true\n", "{script}");
	}
}

#[test]
fn a_command_line_path_is_relative_to_the_current_directory() {
	let workspace = Workspace::new("input-path");
	std::fs::create_dir(workspace.path.join("scripts")).expect("a script directory");
	workspace.file("input.mata", NFA);
	workspace.file(
		"scripts/input.mata",
		"@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q0\n",
	);
	workspace.file(
		"scripts/job.matasc",
		"(print (nfa:number-of-states (nfa:load $1)))\n(print (nfa:number-of-states (nfa:load \"input.mata\")))",
	);
	let output = Command::new(env!("CARGO_BIN_EXE_mata"))
		.args(["script", "run", "scripts/job.matasc", "input.mata"])
		.current_dir(&workspace.path)
		.output()
		.expect("the mata binary runs");
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "2\n1\n");
}

#[test]
fn pop_drops_the_option_changes_of_its_scope() {
	let output = run_script(
		"(push)\n(set-option :time-operations true)\n(pop)\n(print (get-option :time-operations))",
		true,
		&[],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "false\n");
}

#[test]
fn a_run_time_error_names_the_place_of_a_nested_argument() {
	let output = run_script(
		"(print (nfa:union-nondeterministic\n  (nfa:load \"missing.mata\")\n  (nfa:load \"missing.mata\")))",
		true,
		&[],
	);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).ends_with(" at 2:3\n"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn as_checks_compound_sorts_and_narrows_an_automaton() {
	let workspace = Workspace::new("as-sorts");
	let a = workspace.file("a.mata", NFA);
	let output = run_script(
		"(declare-input u Automaton)\n(print (nfa:number-of-states (as u Nfa)))\n\
		 (print (automaton:number-of-states (as u Automaton)))\n\
		 (print (as (list 1 2) (List Int)))\n(print (as none (Option Int)))",
		true,
		&[&a],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "2\n2\n1\n2\nnone\n");
}

#[test]
fn a_failed_runtime_sort_check_names_the_concrete_automaton_kind() {
	let workspace = Workspace::new("as-actual-sort");
	let t = workspace.file("t.mata", NFT);
	let output = run_script(
		&format!("(print (as (automaton:load \"{t}\") Nfa))"),
		true,
		&[],
	);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("expected Nfa, found Nft"),
		"{}",
		stderr(&output)
	);

	let a = workspace.file("a.mata", NFA);
	let output = run_script(
		&format!("(define a Nft (automaton:load \"{a}\"))"),
		true,
		&[],
	);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("expected Nft, found Nfa"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn a_sort_annotation_checks_the_value_not_its_first_element() {
	let output = run_script(
		"(define x (Option Int) none)\n(define xs (List Int) (list))\n(print x)\n(print (list:length xs))",
		true,
		&[],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "none\n0\n");
	for (script, message) in [
		(
			"(define xs (List Int) (list 1 \"a\"))",
			"expected (List Int), found (List Any)",
		),
		(
			"(define xs (List Automaton) (list 1))",
			"expected (List Automaton), found (List Int)",
		),
	] {
		let output = run_script(script, false, &[]);
		assert_eq!(status(&output), 2, "{script}");
		assert!(stderr(&output).contains(message), "{}", stderr(&output));
	}
}

#[test]
fn an_input_no_declaration_takes_is_an_error_without_the_check() {
	let workspace = Workspace::new("unchecked-inputs");
	let a = workspace.file("a.mata", NFA);
	let output = run_script("(declare-input x Nfa)\n(print 1)", false, &[&a, &a]);
	assert_eq!(status(&output), 2, "{}", stdout(&output));
	assert_eq!(
		stderr(&output),
		"mata: 1 positional inputs are left over; declare an input for each, or use declare-inputs\n"
	);
	let named = format!("xs={a}");
	let output = mata([
		"script",
		"run",
		"--no-check",
		"--input",
		named.as_str(),
		"--expression",
		"(declare-inputs xs (List Nfa))\n(print 1)",
	]);
	assert_eq!(status(&output), 2, "{}", stdout(&output));
	assert_eq!(
		stderr(&output),
		"mata: --input xs: the script declares no input 'xs'\n"
	);
}

// nfa: optional parameters and nfa operations
#[test]
fn optional_parameters_are_keyword_arguments_of_their_sort() {
	let workspace = Workspace::new("optional-parameters");
	let a = workspace.file("a.mata", NFA);
	let script = "(define ab (nfa:concatenate (nfa:create-single-word-nfa (word \"a\")) \
	              (nfa:create-single-word-nfa (word \"b\")) :use-epsilon true))\n\
	              (print (nfa:print-to-mata ab))\n\
	              (print (nfa:in-language? ab (word \"a\" \"b\")))";
	let output = run_script(script, true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert!(
		stdout(&output).contains("q1 <eps> q2"),
		"{}",
		stdout(&output)
	);
	assert!(stdout(&output).ends_with("true\n"), "{}", stdout(&output));

	let defaulted = "(set-option :default (nfa:concatenate :use-epsilon true))\n\
	                 (print (nfa:number-of-transitions (nfa:concatenate (nfa:create-single-word-nfa (word \"a\")) \
	                 (nfa:create-single-word-nfa (word \"b\")))))";
	let output = run_script(defaulted, true, &[]);
	assert_eq!((status(&output), stdout(&output)), (0, "3\n".to_owned()));

	let wrong_sort = run_script(
		"(nfa:concatenate (nfa:create-empty-string-nfa) (nfa:create-empty-string-nfa) :use-epsilon \"yes\")",
		true,
		&[],
	);
	assert_eq!(status(&wrong_sort), 2);
	assert!(
		stderr(&wrong_sort)
			.contains("the value of :use-epsilon must be of sort Bool, found String"),
		"{}",
		stderr(&wrong_sort)
	);

	let direct = mata(["nfa", "concatenate", &a, &a, "--hint", "use-epsilon=true"]);
	assert_eq!(status(&direct), 0, "{}", stderr(&direct));
	assert!(stdout(&direct).contains("<eps>"), "{}", stdout(&direct));
	let bad = mata(["nfa", "concatenate", &a, &a, "--hint", "use-epsilon=maybe"]);
	assert_eq!(status(&bad), 2);
	assert_eq!(
		stderr(&bad),
		"mata: :use-epsilon of nfa:concatenate must be of sort Bool, not \"maybe\"\n"
	);
	let help = stdout(&mata(["nfa", "--help"]));
	assert!(lists(&help, "concatenate NFA NFA [NFA…]"), "{help}");
	let help = stdout(&mata(["nfa", "concatenate", "--help"]));
	assert!(help.contains("use-epsilon=Bool"), "{help}");
}

// NFA operations served by the bridge functions added with them
#[test]
fn nfa_operations_of_the_whole_bridge_run_in_a_script() {
	let script = "(define ab (nfa:create-single-word-nfa (word \"a\" \"b\")))\n\
	              (print (nfa:deterministic? (nfa:as-dfa (nfa:create-from-regex \"a|b\"))))\n\
	              (print (nfa:in-language? (nfa:concatenate-nth-power ab 2) (word \"a\" \"b\" \"a\" \"b\")))\n\
	              (print (nfa:in-language? (nfa:left-quotient ab (nfa:create-single-word-nfa (word \"a\"))) (word \"b\")))\n\
	              (print (nfa:in-language? (nfa:right-quotient ab (nfa:create-single-word-nfa (word \"b\"))) (word \"a\")))\n\
	              (print (nfa:in-language? (nfa:get-one-letter-automaton ab :abstract-symbol \"x\") (word \"x\" \"x\")))\n\
	              (print (nfa:flat? ab))\n\
	              (print (nfa:flat? (nfa:create-from-regex \"(a|b)*\")))\n\
	              (print (nfa:in-language-prefix? ab (word \"a\" \"b\" \"c\")))\n\
	              (print (nfa:number-of-states (nfa:create-random-nfa-tabakov-vardi 4 2 \"1\" \"0.5\" :seed 3)))";
	let output = run_script(script, true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(
		stdout(&output),
		"true\ntrue\ntrue\ntrue\ntrue\ntrue\nfalse\ntrue\n4\n"
	);
}

#[test]
fn nfa_operations_report_a_requirement_of_the_library() {
	let incomplete = "(print (nfa:union-deterministic-complete (nfa:create-single-word-nfa (word \"a\")) \
	                  (nfa:create-single-word-nfa (word \"b\"))))";
	let output = run_script(incomplete, true, &[]);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("union_det_complete requires automata complete over the alphabet"),
		"{}",
		stderr(&output)
	);

	let not_utf8 = "(set-option :alphabet \"bytes\")\n\
	                 (print (nfa:decode-utf8 (nfa:create-single-word-nfa (word \"\\xC4\" \"A\"))))";
	let output = run_script(not_utf8, true, &[]);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("the automaton is not UTF-8 encoded"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn nfa_operations_take_their_optional_parameters_as_keywords() {
	let product = "(define a (nfa:create-single-word-nfa (word \"a\")))\n\
	               (print (nfa:in-language? (nfa:product (nfa:make-complete a) (nfa:make-complete a) \
	               :final-condition \"or\") (word \"a\")))";
	let output = run_script(product, true, &[]);
	assert_eq!((status(&output), stdout(&output)), (0, "true\n".to_owned()));

	let unknown_value = run_script(
		"(nfa:product (nfa:create-empty-string-nfa) (nfa:create-empty-string-nfa) :final-condition \"nand\")",
		true,
		&[],
	);
	assert_eq!(status(&unknown_value), 2);
	assert!(
		stderr(&unknown_value)
			.contains(":final-condition of nfa:product is \"and\" or \"or\", not \"nand\""),
		"{}",
		stderr(&unknown_value)
	);

	let wrong_sort = run_script(
		"(nfa:product (nfa:create-empty-string-nfa) (nfa:create-empty-string-nfa) :final-condition 3)",
		true,
		&[],
	);
	assert_eq!(status(&wrong_sort), 2);
	assert!(
		stderr(&wrong_sort)
			.contains("the value of :final-condition must be of sort String, found Int"),
		"{}",
		stderr(&wrong_sort)
	);

	let seed = run_script(
		"(nfa:create-random-nfa-tabakov-vardi 2 1 \"0\" \"0\" :seed 4294967296)",
		true,
		&[],
	);
	assert_eq!(status(&seed), 2);
	assert!(
		stderr(&seed).contains(":seed of nfa:create-random-nfa-tabakov-vardi must be below 2^32"),
		"{}",
		stderr(&seed)
	);

	let direct = mata([
		"nfa",
		"create-random-nfa-tabakov-vardi",
		"3",
		"2",
		"1",
		"0.5",
		"--hint",
		"seed=7",
	]);
	assert_eq!(status(&direct), 0, "{}", stderr(&direct));
	assert!(
		stdout(&direct).starts_with("@NFA-explicit\n"),
		"{}",
		stdout(&direct)
	);
}

#[test]
fn predicate_abstraction_uses_nfa_lists_and_language_options() {
	let script = "(set-option :alphabet \"bytes\")\n\
	              (define subject (nfa:create-from-regex \"(a|b)*a(a|b)\"))\n\
	              (define bad (nfa:create-from-regex \"(a|b)*b(a|b)\"))\n\
	              (define abstraction (nfa:collapse-by-predicates subject \
	              (list bad (nfa:create-from-regex \"b*\"))))\n\
	              (print (nfa:included? subject abstraction))\n\
	              (print (nfa:intersection-empty? abstraction bad))\n\
	              (print (nfa:included? subject (nfa:collapse-by-predicates subject (list))))\n\
	              (define suffix (nfa:create-from-regex \"ac\"))\n\
	              (define predicate (nfa:create-from-regex \"ac\"))\n\
	              (define states (nfa:collapse-by-predicates suffix (list predicate)))\n\
	              (print (nfa:equivalent? suffix states))\n\
	              (define languages (nfa:collapse-by-predicates suffix (list predicate) \
	              :granularity \"languages\" :direction \"forward\"))\n\
	              (print (nfa:in-language? languages (word \"a\")))\n\
	              (print (nfa:in-language? languages (word \"a\" \"c\" \"c\")))\n\
	              (print (nfa:in-language? states (word \"a\")))\n\
	              (define prefix (nfa:create-from-regex \"ca\"))\n\
	              (define backward (nfa:collapse-by-predicates prefix (list (nfa:create-from-regex \"ca\")) \
	              :granularity \"languages\" :direction \"backward\"))\n\
	              (print (nfa:in-language? backward (word \"a\")))\n\
	              (print (nfa:in-language? backward (word \"c\" \"c\" \"a\")))\n\
	              (print (nfa:in-language? backward (word \"c\")))";
	let output = run_script(script, true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(
		stdout(&output),
		"true\ntrue\ntrue\ntrue\ntrue\ntrue\nfalse\ntrue\ntrue\nfalse\n"
	);
}

#[test]
fn predicate_abstraction_rejects_bad_options_and_predicate_list_elements() {
	for (keyword, value) in [("granularity", "residuals"), ("direction", "upward")] {
		let script = format!(
			"(nfa:collapse-by-predicates (nfa:create-empty-string-nfa) (list) :{keyword} \"{value}\")"
		);
		let output = run_script(&script, true, &[]);
		assert_eq!(status(&output), 2);
		assert!(
			stderr(&output).contains(&format!("nfa:collapse-by-predicates: :{keyword} is")),
			"{}",
			stderr(&output)
		);
		assert!(stderr(&output).contains(value), "{}", stderr(&output));
	}

	let output = run_script(
		"(nfa:collapse-by-predicates (nfa:create-empty-string-nfa) \
		 (list (nfa:create-empty-string-nfa) 3))",
		true,
		&[],
	);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("expected an Nfa, found Int"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn nfa_queries_of_the_whole_bridge_report_their_words() {
	let workspace = Workspace::new("nfa-whole-bridge");
	let a = workspace.file("a.mata", NFA);
	let ab = workspace.file(
		"ab.mata",
		"@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q2\nq0 a q1\nq1 b q2\n",
	);

	let difference = mata(["nfa", "get-word-from-language-difference", &a, &ab]);
	assert_eq!(status(&difference), 0, "{}", stderr(&difference));
	assert_eq!(stdout(&difference), "a\n");

	let complement = mata(["nfa", "get-word-from-complement", &a]);
	assert_eq!(status(&complement), 0, "{}", stderr(&complement));
	assert_eq!(stdout(&complement), "ε\n");

	let prefix = mata(["nfa", "in-language-prefix?", &a, "b"]);
	assert_eq!(
		(status(&prefix), stdout(&prefix)),
		(1, "false\n".to_owned())
	);

	let flat = mata(["nfa", "flat?", &a]);
	assert_eq!((status(&flat), stdout(&flat)), (0, "true\n".to_owned()));

	let help = stdout(&mata(["nfa", "product", "--help"]));
	assert!(
		one_line(&help).contains("final-condition=String, first-epsilon=Symbol"),
		"{help}"
	);
}

// NFT operations served by the bridge functions added with them
#[test]
fn nft_operations_of_the_whole_bridge_run_in_a_script() {
	let script = "(set-option :alphabet \"bytes\")\n\
	              (define one (nft:create-single-word-nft (word \"a\")))\n\
	              (print (nft:in-language? one (word \"a\")))\n\
	              (print (nft:in-language? one (word \"b\")))\n\
	              (print (nft:in-language? one (word \"a\" \"b\") :match-prefix true))\n\
	              (print (nft:in-language? one (word \"a\" \"b\")))\n\
	              (print (nft:has-epsilon-cycle? one))\n\
	              (print (nft:identical? one one))\n\
	              (print (nft:contains-jump-transitions? (nft:create-sigma-star-nft 2)))\n\
	              (print (nft:complete? (nft:create-sigma-star-nft 2)))\n\
	              (print (nft:universal? (nft:create-sigma-star-nft 2)))\n\
	              (print (nft:number-of-states (nft:complement one)))\n\
	              (print (nft:number-of-states (nft:concatenate-nth-power one 2)))\n\
	              (print (nft:number-of-states (nft:reduce one)))\n\
	              (print (nft:number-of-states (nft:revert one)))\n\
	              (print (nfa:number-of-states (nft:to-nfa-update one)))\n\
	              (print (nft:number-of-states (nft:insert-level one 0)))\n\
	              (print (nft:number-of-states (nft:insert-levels one (list false true))))\n\
	              (print (nft:number-of-states (nft:unwind-jumps one)))\n\
	              (define pair (nft:from-nfa-with-levels-advancing \
	              (nfa:create-single-word-nfa (word \"a\" \"b\")) 2))\n\
	              (print (nft:number-of-states pair))\n\
	              (print (nft:in-language-by-levels? pair (list (word \"a\") (word \"b\"))))";
	let output = run_script(script, true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(
		stdout(&output),
		"true\nfalse\ntrue\nfalse\nfalse\ntrue\nfalse\ntrue\ntrue\n3\n5\n2\n2\n2\n3\n3\n2\n3\ntrue\n"
	);
}

#[test]
fn nft_operations_take_their_optional_parameters_as_keywords() {
	let cycle = "(define cycle (nft:literal :levels 1 :initial (q0) :final (q1) \
	             :transitions ((q0 epsilon q1) (q1 epsilon q0))))";
	let allowed = run_script(
		&format!("{cycle}\n(print (nft:in-language? cycle (word) :has-epsilon-cycles true))"),
		true,
		&[],
	);
	assert_eq!(
		(status(&allowed), stdout(&allowed)),
		(0, "true\n".to_owned()),
		"{}",
		stderr(&allowed)
	);

	let refused = run_script(
		&format!("{cycle}\n(print (nft:in-language? cycle (word) :has-epsilon-cycles false))"),
		true,
		&[],
	);
	assert_eq!(status(&refused), 2);
	assert!(
		stderr(&refused).contains("the transducer has a cycle of epsilon transitions"),
		"{}",
		stderr(&refused)
	);

	for name in ["match-prefix", "has-epsilon-cycles"] {
		let wrong_sort = run_script(
			&format!(
				"(nft:in-language? (nft:create-single-word-nft (word \"a\")) (word \"a\") \
				 :{name} 1)"
			),
			true,
			&[],
		);
		assert_eq!(status(&wrong_sort), 2);
		assert!(
			stderr(&wrong_sort).contains(&format!(
				"the value of :{name} must be of sort Bool, found Int"
			)),
			"{}",
			stderr(&wrong_sort)
		);
	}

	let interleaving = run_script(
		"(nft:in-language? (nft:from-nfa-with-levels-advancing \
		 (nfa:create-single-word-nfa (word \"a\" \"b\")) 2) (word \"a\"))",
		true,
		&[],
	);
	assert_eq!(status(&interleaving), 2);
	assert!(
		stderr(&interleaving).contains("a word of 1 symbols does not interleave 2 levels"),
		"{}",
		stderr(&interleaving)
	);

	let mask = run_script(
		"(nft:insert-levels (nft:create-single-word-nft (word \"a\")) (list true))",
		true,
		&[],
	);
	assert_eq!(status(&mask), 2);
	assert!(
		stderr(&mask).contains("expected 1 levels, found 0"),
		"{}",
		stderr(&mask)
	);

	let workspace = Workspace::new("nft-keywords");
	let one = workspace.file(
		"one.mata",
		"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q1\n%Levels q0:0 q1:0\n%LevelsNum 1\n\
		 q0 a q1\n",
	);
	let direct = mata([
		"nft",
		"in-language?",
		&one,
		"a",
		"--hint",
		"match-prefix=true",
	]);
	assert_eq!(
		(status(&direct), stdout(&direct)),
		(0, "true\n".to_owned()),
		"{}",
		stderr(&direct)
	);

	let help = stdout(&mata(["nft", "in-language?", "--help"]));
	assert!(
		one_line(&help).contains("match-prefix=Bool, has-epsilon-cycles=Bool"),
		"{help}"
	);
}

// Strings operations served by the bridge functions added with them
#[test]
fn strings_operations_of_the_whole_bridge_run_in_a_script() {
	let script = "(set-option :alphabet \"bytes\")\n\
	              (define nfa (nfa:create-from-regex \"ab|b\"))\n\
	              (print (strings:get-shortest-words nfa))\n\
	              (print (strings:get-longest-words nfa))\n\
	              (print (list:length (strings:get-accepted-symbols nfa)))\n\
	              (print (list:nth (strings:get-accepted-symbols nfa) 0))\n\
	              (print (strings:language-epsilon? (nfa:create-empty-string-nfa)))\n\
	              (print (list:length (strings:get-word-lengths nfa)))\n\
	              (print (nft:number-of-states (strings:create-identity \
	              (script-alphabet) :num-of-levels 1)))\n\
	              (print (nft:number-of-states (strings:create-identity (script-alphabet))))\n\
	              (print (nfa:get-words (nfa:remove-epsilon (nft:to-nfa-update (nft:apply \
	              (strings:replace-reluctant-literal (word \"b\") (word \"a\") (script-alphabet)) \
	              (word \"c\" \"b\" \"b\")))) 9))\n\
	              (print (list:length (strings:get-segments \
	              (nfa:create-from-regex \"a\") (list (symbol \"b\")))))\n\
	              (print (nfa:number-of-states (strings:reluctant-nfa nfa)))\n\
	              (print (nft:number-of-states (strings:create-identity-with-single-symbol-replace \
	              (script-alphabet) (symbol \"a\") (word \"b\"))))\n\
	              (print (nfa:get-words (nfa:remove-epsilon (nft:to-nfa-update (nft:apply \
	              (strings:replace-reluctant-regex \"a+\" (word \"b\") (script-alphabet)) \
	              (word \"c\" \"a\" \"a\")))) 9))\n\
	              (print (nft:number-of-states (strings:replace-reluctant-single-symbol \
	              (symbol \"a\") (word \"b\") (script-alphabet))))\n\
	              (print (strings:get-words-of-lengths \
	              (strings:create-identity (script-alphabet)) (list 1 1)))";
	let output = run_script(script, true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(
		stdout(&output),
		"b\na b\n1\nb\ntrue\n2\n1\n257\nc a a\n1\n3\n257\nc b b\n257\n\\x00\n\\x00\n"
	);
}

#[test]
fn strings_operations_take_their_optional_parameters_as_keywords() {
	let levels = run_script(
		"(set-option :alphabet \"bytes\")\n\
		 (print (nft:number-of-states (strings:create-identity \
		 (script-alphabet) :num-of-levels 1)))\n\
		 (print (nft:number-of-states (strings:create-identity \
		 (script-alphabet) :num-of-levels 3)))",
		true,
		&[],
	);
	assert_eq!(
		(status(&levels), stdout(&levels)),
		(0, "1\n513\n".to_owned()),
		"{}",
		stderr(&levels)
	);

	let wrong_sort = run_script(
		"(strings:create-identity (script-alphabet) :num-of-levels \"two\")",
		true,
		&[],
	);
	assert_eq!(status(&wrong_sort), 2);
	assert!(
		stderr(&wrong_sort)
			.contains("the value of :num-of-levels must be of sort Int, found String"),
		"{}",
		stderr(&wrong_sort)
	);

	// The lengths of `get-words-of-lengths` are one per level of the transducer.
	let mismatch = run_script(
		"(strings:get-words-of-lengths (strings:create-identity (script-alphabet)) (list 1))",
		true,
		&[],
	);
	assert_eq!(status(&mismatch), 2);
	assert!(
		stderr(&mismatch).contains("expected 2 levels, found 1"),
		"{}",
		stderr(&mismatch)
	);
}

#[test]
fn time_operations_records_the_strings_calls() {
	let output = run_script(
		"(set-option :time-operations true)\n\
		 (strings:language-epsilon? (nfa:create-empty-string-nfa))",
		true,
		&[],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let text = stdout(&output);
	let labels: Vec<&str> = text
		.lines()
		.map(|line| line.split_once(": ").expect("a record").0)
		.collect();
	assert_eq!(
		labels,
		["nfa:create-empty-string-nfa", "strings:language-epsilon?"]
	);
}

#[test]
fn automaton_operations_call_the_operation_of_the_operand_kind() {
	let workspace = Workspace::new("automaton-namespace");
	let nfa = workspace.file("a.mata", NFA);
	let nft = workspace.file("t.mata", NFT);
	let script = "(declare-input a Nfa)\n(declare-input t Nft)\n\
	              (print (automaton:deterministic? (automaton:determinize a)))\n\
	              (print (automaton:number-of-states t))\n\
	              (print (automaton:number-of-transitions t))";
	let output = run_script(script, true, &[&nfa, &nft]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "true\n2\n2\n");

	let mixed = run_script(
		"(declare-input a Nfa)\n(declare-input t Nft)\n(print (automaton:intersection a t))",
		true,
		&[&nfa, &nft],
	);
	assert_eq!(status(&mixed), 2, "{}", stdout(&mixed));
	assert!(
		stderr(&mixed).contains(
			"'automaton:intersection' got an Nfa and an Nft; convert one with \
			 nft:from-nfa-with-levels-zero or nft:to-nfa"
		),
		"{}",
		stderr(&mixed)
	);
}

#[test]
fn intermediate_automata_construct_into_their_minterms() {
	let script = format!(
		"(define a (list:nth (intermediate:parse-from-mata \"{BITS_A}\") 0))\n\
		 (define b (list:nth (intermediate:parse-from-mata \"{BITS_B}\") 0))\n\
		 (define both (intermediate:mintermize (list a b)))\n\
		 (print (nfa:construct (list:nth both 0)))\n\
		 (print (nfa:construct (list:nth both 1)))\n\
		 (check (nfa:intersection-empty? (nfa:construct (list:nth both 0)) \
		 (nfa:construct (list:nth both 1))))"
	);
	let output = run_script(&script, true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let automaton = |symbol: char| {
		format!("@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q1\nq0 {symbol} q1\n")
	};
	assert_eq!(
		stdout(&output),
		format!("{}{}true\n", automaton('0'), automaton('1'))
	);
}

#[test]
fn time_operations_records_the_automaton_and_intermediate_calls() {
	let script = format!(
		"(set-option :time-operations true)\n\
		 (print (automaton:number-of-states (nfa:create-from-regex \"a\")))\n\
		 (define one (list:nth (intermediate:parse-from-mata \"{NFA}\") 0))\n\
		 (print (nfa:construct one))"
	);
	let output = run_script(&script, true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let text = stdout(&output);
	let labels: Vec<&str> = text
		.lines()
		.filter_map(|line| line.split_once(": "))
		.map(|(label, _)| label)
		.collect();
	assert_eq!(
		labels,
		[
			"nfa:create-from-regex",
			"automaton:number-of-states",
			"intermediate:parse-from-mata",
			"nfa:construct"
		]
	);
}

#[test]
fn strings_direct_commands_read_an_automaton_from_a_file() {
	let workspace = Workspace::new("strings-direct");
	let nfa = workspace.file("nfa.mata", NFA);

	for operation in ["get-shortest-words", "get-accepted-symbols"] {
		let output = mata(["strings", operation, &nfa]);
		assert_eq!(
			(status(&output), stdout(&output)),
			(0, "a\n".to_owned()),
			"{}",
			stderr(&output)
		);
	}

	let epsilon = mata(["strings", "language-epsilon", &nfa]);
	assert_eq!(
		(status(&epsilon), stdout(&epsilon)),
		(1, "false\n".to_owned()),
		"{}",
		stderr(&epsilon)
	);

	let help = mata(["strings", "--help"]);
	assert!(
		lists(&stdout(&help), "get-accepted-symbols NFA"),
		"{}",
		stdout(&help)
	);

	let alphabet = mata(["strings", "create-identity", &nfa]);
	assert_eq!(status(&alphabet), 2);
	assert!(
		stderr(&alphabet)
			.contains("takes operands that a command line cannot give; use it in a script"),
		"{}",
		stderr(&alphabet)
	);
}

#[test]
fn a_loop_restarts_with_the_values_recur_gives() {
	let output = run_script(
		"(set-option :loops-and-recursion true)\n(print (loop ((on true)) (if on (recur false) (list 1 2))))",
		true,
		&[],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "1\n2\n");
}

#[test]
fn a_loop_reaches_the_saturating_union_the_language_page_gives() {
	let workspace = Workspace::new("loop-reachable");
	let initial = workspace.file("initial.mata", NFA);
	let step = workspace.file("step.mata", NFT);
	let bad = workspace.file(
		"bad.mata",
		"@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q2\nq0 a q0\nq1 a q2\n",
	);
	let script = "(mata-script \"0.1.0\")\n(set-option :loops-and-recursion true)\n\
	              (declare-input initial Nfa)\n(declare-input step Nft)\n(declare-input bad Nfa)\n\
	              (define reachable (loop ((reached initial)) \
	              (define next (nfa:union-nondeterministic reached (nft:to-nfa (nft:apply step reached)))) \
	              (if (nfa:included? next reached) reached (recur next))))\n\
	              (print (nfa:number-of-states reachable))\n(check (nfa:intersection-empty? reachable bad))";
	let output = run_script(script, true, &[&initial, &step, &bad]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "4\ntrue\n");
}

#[test]
fn a_function_calls_itself_with_the_loops_option() {
	let workspace = Workspace::new("self-call");
	let initial = workspace.file("initial.mata", NFA);
	let step = workspace.file("step.mata", NFT);
	let script = "(set-option :loops-and-recursion true)\n\
	              (declare-input initial Nfa)\n(declare-input step Nft)\n\
	              (define (saturate (reached Nfa)) \
	              (define next (nfa:union-nondeterministic reached (nft:to-nfa (nft:apply step reached)))) \
	              (if (nfa:included? next reached) reached (saturate next)))\n\
	              (print (nfa:number-of-states (saturate initial)))";
	let output = run_script(script, true, &[&initial, &step]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "4\n");
}

#[test]
fn a_loop_takes_the_termination_guarantee_away() {
	let script = "(mata-script \"0.1.0\")\n(set-option :loops-and-recursion true)\n(loop ((on true)) (if on (recur false) false))";
	let output = mata(["script", "check", "--expression", script]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stderr(&output), "termination: not-guaranteed\n");
}

#[test]
fn check_rejects_the_loops_option_after_the_first_other_form() {
	let output = mata([
		"script",
		"check",
		"--expression",
		"(print 1)\n(set-option :loops-and-recursion true)",
	]);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains(":loops-and-recursion must be set before the first form"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn check_rejects_loops_in_a_portable_core_script() {
	let core = "(mata-script \"0.1.0\" :profile core)\n";
	for (script, message) in [
		(
			"(set-option :loops-and-recursion true)",
			"a portable core script cannot turn on :loops-and-recursion",
		),
		(
			"(loop ((on true)) on)",
			"'loop' is not in the portable core",
		),
		("(recur 1)", "'recur' is not in the portable core"),
	] {
		let output = mata([
			"script",
			"check",
			"--expression",
			&format!("{core}{script}"),
		]);
		assert_eq!(status(&output), 2, "{script}");
		assert!(
			stderr(&output).contains(message),
			"{script}: {}",
			stderr(&output)
		);
	}
}

#[test]
fn check_rejects_recur_without_a_loop_and_out_of_its_last_place() {
	for (script, message) in [
		(
			"(set-option :loops-and-recursion true)\n(define x (recur 1))",
			"'recur' must be inside a loop",
		),
		(
			"(set-option :loops-and-recursion true)\n(loop ((on true)) (recur on) 2)",
			"'recur' must be the last thing a loop body evaluates",
		),
	] {
		let output = mata(["script", "check", "--expression", script]);
		assert_eq!(status(&output), 2, "{script}");
		assert!(stderr(&output).contains(message), "{}", stderr(&output));
	}
}

#[test]
fn check_rejects_recur_with_the_wrong_number_or_sort_of_values() {
	for (script, message) in [
		(
			"(set-option :loops-and-recursion true)\n(loop ((on true) (off false)) (recur on))",
			"recur takes 2 values, one for each name of the loop; 1 given",
		),
		(
			"(set-option :loops-and-recursion true)\n(loop ((on true)) (recur 1))",
			"recur gives 'on' a Int, but the loop started it as Bool",
		),
	] {
		let output = mata(["script", "check", "--expression", script]);
		assert_eq!(status(&output), 2, "{script}");
		assert!(stderr(&output).contains(message), "{}", stderr(&output));
	}
}

#[test]
fn a_recursion_that_never_stops_hits_the_depth_limit() {
	let script =
		"(set-option :loops-and-recursion true)\n(define (f (on Bool)) (f on))\n(print (f true))";
	let output = run_script(script, false, &[]);
	assert_eq!(status(&output), 2, "{}", stdout(&output));
	assert!(
		stderr(&output).contains("function calls nest deeper than 1000"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn deep_source_nesting_is_an_error_not_a_stack_overflow() {
	// Ten thousand nested applications once overflowed the stack of the interpreter; the script
	// goes through standard input, because a command line cannot hold it.
	let nested = format!("{}1{}", "(let ((a ".repeat(10_000), ")) a)".repeat(10_000));
	let output = mata_with_stdin(["script", "run", "-"], &format!("(print {nested})\n"));
	assert_eq!(status(&output), 2, "{}", stdout(&output));
	assert!(
		stderr(&output).contains("expressions nest deeper than 1000"),
		"{}",
		stderr(&output)
	);
	// The check runs the same walk, and the REPL parses with the same limit.
	let output = mata_with_stdin(["script", "check", "-"], &nested);
	assert_eq!(status(&output), 2, "{}", stdout(&output));
	assert!(
		stderr(&output).contains("expressions nest deeper than 1000"),
		"{}",
		stderr(&output)
	);
	let output = mata_with_stdin(["script", "repl"], &format!("{nested}\n"));
	assert_eq!(status(&output), 2, "{}", stdout(&output));
	assert!(
		stderr(&output).contains("expressions nest deeper than 1000"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn deep_recursion_hits_the_depth_limit_before_the_stack_runs_out() {
	// A non-tail recursion of 999 levels once overflowed the stack of a debug build before the
	// limit of the interpreter was reported.
	let script = "(set-option :loops-and-recursion true)\n\
		      (define (f x) (if (= x 0) 0 (+ 1 (f (- x 1)))))\n\
		      (print (f 999))";
	let output = run_script(script, false, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "999\n");
	let script = script.replace("(f 999)", "(f 1000)");
	let output = run_script(&script, false, &[]);
	assert_eq!(status(&output), 2, "{}", stdout(&output));
	assert!(
		stderr(&output).contains("function calls nest deeper than 1000"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn deeply_nested_values_are_dropped_printed_and_compared() {
	// A value nested a million lists deep once overflowed the stack when it was dropped.
	let build = "(list:fold (lambda (acc i) (list acc)) (list) (list:range 0 1000000))";
	let output = run_script(&format!("(define x {build})\n(echo \"built\")"), false, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "built\n");
	// Two independently built values of the same shape are equal, and `to-string` shows a list
	// nested deeper than the walk limit as `…` instead of following it down.
	let build = "(list:fold (lambda (acc i) (list acc)) (list) (list:range 0 60000))";
	let output = run_script(
		&format!("(define lhs {build})\n(define rhs {build})\n(print (= lhs rhs))"),
		false,
		&[],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "true\n");
	let output = run_script(
		"(print (to-string (list:fold (lambda (acc i) (list acc)) (list) (list:range 0 200000))))",
		false,
		&[],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "…\n");
}

#[test]
fn a_shared_list_is_measured_once_how_often_it_is_held() {
	// Doubling a list at every round leaves one walk path per copy: 30 rounds of `(list acc acc)`
	// on a list nested 10 deep are 2^30 paths of about 40 levels each. The walk remembers the
	// height of a list by its identity, so the shared tree costs one measurement, and the deep
	// chain after it decides the `…` without the shared tree being walked again.
	let base = "(list:fold (lambda (acc i) (list acc)) (list) (list:range 0 10))";
	let shared = format!("(list:fold (lambda (acc i) (list acc acc)) {base} (list:range 0 30))");
	let deep = "(list:fold (lambda (acc i) (list acc)) (list) (list:range 0 100001))";
	let output = run_script(
		&format!(
			"(define deep {deep})\n(define shared {shared})\n(print (to-string (list deep shared)))"
		),
		false,
		&[],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "…\n");
}

#[test]
fn a_scalar_below_a_shared_list_counts_against_the_limit_either_way() {
	// A list holds a scalar child one level below itself, which the height remembered for the
	// list has to count: `x` with 99999 wrappers ends in its `1` at 100000 lists. Held first
	// through one more wrapper, the walk of `x` misses that scalar, so the shallower copy of `x`
	// later passed the limit on the saved height, and the element order decided whether
	// `to-string` abbreviated.
	let output = run_script(
		"(define x (list:fold (lambda (acc i) (list acc)) 1 (list:range 0 99999)))\n\
		 (print (to-string (list (list x) x)))\n\
		 (print (to-string (list x (list x))))",
		false,
		&[],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "…\n…\n");
}

#[test]
fn list_range_rejects_bounds_it_cannot_honor() {
	for (script, message) in [
		(
			"(print (list:range (- 0 2) 2))",
			"list:range needs a start of at least 0, not -2",
		),
		(
			"(print (list:range 0 16777217))",
			"the span must be at most 16777216",
		),
	] {
		let output = run_script(script, false, &[]);
		assert_eq!(status(&output), 2, "{}", stderr(&output));
		assert!(stderr(&output).contains(message), "{}", stderr(&output));
	}
	// `(list:range 3 0)` stays empty, as the language page specifies.
	let output = run_script("(print (list:range 3 0))", false, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "");
}

#[test]
fn to_string_shows_a_list_on_one_line() {
	for (script, expected) in [
		(
			"(print (to-string (list 1 (list 2 3) \"a\")))",
			"(1 (2 3) a)\n",
		),
		("(print (to-string (list)))", "()\n"),
	] {
		let output = run_script(script, false, &[]);
		assert_eq!(status(&output), 0, "{}", stderr(&output));
		assert_eq!(stdout(&output), expected);
	}
}

#[test]
fn trace_writes_every_library_call_and_its_hints_to_standard_error() {
	let workspace = Workspace::new("trace");
	let a = workspace.file("a.mata", NFA);
	let script = "(set-option :trace true)\n(set-option :default (nfa:included? :algorithm \"naive\"))\n\
	              (declare-input a Nfa)\n(print (nfa:included? a a))\n\
	              (print (nfa:included? a a :algorithm \"antichains\"))";
	let output = run_script(script, true, &[&a]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "true\ntrue\n");
	assert_eq!(
		stderr(&output),
		"mata: trace: nfa:included? :algorithm \"naive\"\n\
		 mata: trace: nfa:included? :algorithm \"antichains\"\n"
	);
}

#[test]
fn the_optimizer_calls_one_operation_for_an_intersection_emptiness_and_runs_it_once() {
	let workspace = Workspace::new("optimizer");
	let a = workspace.file("a.mata", NFA);
	let script = "(mata-script \"0.1.0\")\n(set-option :optimize true)\n(set-option :time-operations true)\n\
	              (declare-input a Nfa)\n\
	              (print (nfa:language-empty? (nfa:intersection a a)))\n\
	              (print (nfa:language-empty? (nfa:intersection a a)))";
	let output = run_script(script, true, &[&a]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let text = stdout(&output);
	let records: Vec<&str> = text.lines().filter(|line| *line != "false").collect();
	assert_eq!(records.len(), 2, "{text}");
	assert!(records[0].starts_with("parsing: "), "{text}");
	assert!(
		records[1].starts_with("nfa:intersection-empty?: "),
		"{text}"
	);
}

/// Decisions over operations on automata, which the optimizer runs as lazy queries.
const LAZIFIED: &str = "(set-option :trace true)\n\
	(define a (nfa:create-from-regex \"a(a|b)*\"))\n(define b (nfa:create-from-regex \"(a|b)*b\"))\n\
	(print (nfa:included? (nfa:intersection a b) a))\n\
	(print (nfa:equivalent? (nfa:union-nondeterministic a b) (nfa:union-nondeterministic b a)))\n\
	(print (nfa:universal? (nfa:union-nondeterministic a (nfa:complement a))))\n\
	(print (nfa:universal? (nfa:union-nondeterministic a b)))\n\
	(print (nfa:language-empty? (nfa:language-difference a (nfa:minimize (nfa:determinize a)))))\n\
	(print (nfa:language-empty? (nfa:intersection a (nfa:complement b))))\n\
	(print (nfa:equivalent? a (nfa:intersection a b)))\n\
	(print (nfa:language-empty? (nfa:intersection a b)))\n";

#[test]
fn the_optimizer_runs_a_decision_over_operations_as_one_lazy_query() {
	let script =
		format!("(set-option :alphabet \"bytes\")\n(set-option :optimize true)\n{LAZIFIED}");
	let output = run_script(&script, true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let written = run_script(
		&script.replace("(set-option :optimize true)\n", ""),
		true,
		&[],
	);
	assert_eq!(status(&written), 0, "{}", stderr(&written));
	assert_eq!(stdout(&output), stdout(&written));
	assert_eq!(
		stdout(&output),
		"true\ntrue\ntrue\nfalse\ntrue\nfalse\nfalse\nfalse\n"
	);
	// No operation of the operands is built; the plain intersection emptiness stays a library call.
	let trace = stderr(&output);
	let mut expected = vec!["mata: trace: lazy:empty?"; 7];
	expected.push("mata: trace: nfa:intersection-empty?");
	assert_eq!(
		trace.lines().skip(2).collect::<Vec<_>>(),
		expected,
		"{trace}"
	);
}

#[test]
fn the_optimizer_applies_a_complement_whose_operand_reads_symbols_outside_the_script_alphabet() {
	// Under "on-the-fly", the byte symbols of regular expressions are not in the script alphabet, which the
	// complement is taken over; a lazy query would complement over them too.
	let script = format!("(set-option :optimize true)\n{LAZIFIED}");
	let output = run_script(&script, true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let written = run_script(
		&script.replace("(set-option :optimize true)\n", ""),
		true,
		&[],
	);
	assert_eq!(stdout(&output), stdout(&written));
	assert!(
		stderr(&output).contains("mata: trace: nfa:complement\nmata: trace: nfa:union-nondeterministic\nmata: trace: nfa:universal?\n"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn the_optimizer_leaves_out_a_definition_nothing_reads() {
	let workspace = Workspace::new("optimizer-dead");
	let a = workspace.file("a.mata", NFA);
	let script = "(set-option :optimize true)\n(set-option :trace true)\n(declare-input a Nfa)\n\
	              (define unused (nfa:trim a))\n(print 1)";
	let output = run_script(script, true, &[&a]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "1\n");
	assert!(stderr(&output).is_empty(), "{}", stderr(&output));

	let without = run_script(
		&script.replace("(set-option :optimize true)\n", ""),
		true,
		&[&a],
	);
	assert_eq!(stderr(&without), "mata: trace: nfa:trim\n");
}

// Review of #1039: declarations, sorts, direct operands, DOT labels and the output file

#[test]
fn a_form_before_the_declarations_can_create_an_input() {
	let workspace = Workspace::new("created-input");
	let made = workspace.path.join("made.mata");
	let made = made.to_str().expect("a UTF-8 path");
	let script = "(set-info :x-created (write \"@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q0\n\" $1))\n\
	              (declare-input a Nfa)\n(print (nfa:number-of-states a))";
	for checked in [true, false] {
		std::fs::remove_file(made).ok();
		let output = run_script(script, checked, &[made]);
		assert_eq!(status(&output), 0, "{}", stderr(&output));
		assert_eq!(stdout(&output), "1\n");
	}
}

#[test]
fn an_annotation_takes_a_function_and_an_option_takes_its_inner_sort() {
	for script in [
		"(define f Function (lambda (x) x))\n(print (f 1))",
		"(define (g x) x)\n(define h Function g)\n(print (h 1))",
	] {
		for checked in [true, false] {
			let output = run_script(script, checked, &[]);
			assert_eq!(status(&output), 0, "{script}: {}", stderr(&output));
			assert_eq!(stdout(&output), "1\n");
		}
	}
	let option = "(define w (Option Word) (word \"a\"))\n(print (none? w))";
	for checked in [true, false] {
		let output = run_script(option, checked, &[]);
		assert_eq!(status(&output), 0, "{}", stderr(&output));
		assert_eq!(stdout(&output), "false\n");
	}
	let wrong = run_script("(define f Int (lambda (x) x))", true, &[]);
	assert_eq!(status(&wrong), 2);
	assert!(
		stderr(&wrong).contains("'f' is a function, not a Int"),
		"{}",
		stderr(&wrong)
	);
}

#[test]
fn a_direct_nft_apply_takes_an_automaton_operand() {
	let workspace = Workspace::new("direct-apply");
	let nft = workspace.file("t.mata", NFT);
	let nfa = workspace.file("a.mata", NFA);
	let help = stdout(&mata(["nft", "--help"]));
	assert!(lists(&help, "apply NFT NFA"), "{help}");
	let output = mata(["nft", "apply", &nft, &nfa]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert!(
		stdout(&output).starts_with("@NFT-explicit"),
		"{}",
		stdout(&output)
	);
}

#[test]
fn an_explicit_dot_number_label_stays_numeric_after_an_escaped_name() {
	let workspace = Workspace::new("dot-numbers");
	let named = workspace.file(
		"named.dot",
		"digraph finiteAutomaton {\n0 -> 1 [label=\"\\<5>\"];\ni0 -> 0;\n}\n",
	);
	let numbered = workspace.file(
		"numbered.dot",
		"digraph finiteAutomaton {\n0 -> 1 [label=\"<5>\"];\ni0 -> 0;\n}\n",
	);
	let output = mata([
		"convert", "--from", "dot", "--to", "mata", &named, &numbered,
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let text = stdout(&output);
	let (first, second) = text.split_once("\n\n").expect("two sections");
	assert!(first.ends_with("q0 <5> q1"), "{text}");
	assert!(second.ends_with("q0 5 q1\n"), "{text}");
}

#[test]
fn the_output_cannot_be_the_script() {
	let workspace = Workspace::new("output-script");
	let script = workspace.file("program.matasc", "(print 1)\n");
	let output = mata(["script", "run", &script, "--output", &script]);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("is the script"),
		"{}",
		stderr(&output)
	);
	assert_eq!(workspace.read("program.matasc"), "(print 1)\n");
}

// Review of #1039: standard output, script sources, DOT shapes and tooltips, inputs, memo witnesses, loads

#[test]
fn a_closed_standard_output_is_an_error_not_a_panic() {
	let workspace = Workspace::new("closed-stdout");
	let a = workspace.file("a.mata", NFA);
	for arguments in [vec!["nfa", "trim", a.as_str()], vec!["formats"]] {
		let (reader, writer) = std::io::pipe().expect("a pipe");
		drop(reader);
		let output = Command::new(env!("CARGO_BIN_EXE_mata"))
			.args(&arguments)
			.stdout(writer)
			.stderr(Stdio::piped())
			.output()
			.expect("the mata binary runs");
		assert_eq!(status(&output), 2, "{arguments:?}: {}", stderr(&output));
		assert!(
			stderr(&output).contains("cannot write standard output"),
			"{arguments:?}: {}",
			stderr(&output)
		);
	}
}

#[test]
fn the_script_option_reads_standard_input_for_a_dash() {
	for subcommand in ["run", "check"] {
		let output = mata_with_stdin(["script", subcommand, "--script", "-"], "(print 1)\n");
		assert_eq!(status(&output), 0, "{subcommand}: {}", stderr(&output));
		let expected = if subcommand == "run" {
			"1\n"
		} else {
			"checked: <stdin>\n"
		};
		assert_eq!(stdout(&output), expected);
	}
}

#[test]
fn a_later_dot_shape_of_a_state_wins() {
	let output = dot_to_mata(
		"digraph finiteAutomaton {\nnode [shape=circle];\n0 [shape=doublecircle];\n0 [shape=circle];\n\
		 1 [shape=circle];\n1 [shape=doublecircle];\n0 -> 1 [label=\"a\"];\ni0 -> 0;\n}\n",
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert!(
		stdout(&output).contains("%Final q1\n"),
		"{}",
		stdout(&output)
	);
}

#[test]
fn a_shortened_dot_label_reads_its_tooltip() {
	let output = dot_to_mata(
		"digraph finiteAutomaton {\n0 -> 1 [label=\"a,...\", tooltip=\"a,b,&lt;7&gt;\"];\ni0 -> 0;\n}\n",
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let text = stdout(&output);
	assert!(
		text.contains("q0 a q1\n") && text.contains("q0 b q1\n") && text.contains("q0 7 q1\n"),
		"{text}"
	);
	assert!(!text.contains("..."), "{text}");
}

#[test]
fn the_zeroth_positional_input_does_not_exist() {
	let output = run_script("(print $0)", false, &[]);
	assert_eq!(status(&output), 2, "{}", stdout(&output));
	assert!(
		stderr(&output).contains("no positional input 0"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn a_remembered_decision_keeps_its_witness() {
	let workspace = Workspace::new("memo-witness");
	let a = workspace.file("a.mata", NFA);
	let b = workspace.file("b.mata", &NFA.replace(" a ", " b "));
	let output = run_script(
		"(set-option :produce-witnesses true)\n(set-option :optimize true)\n\
		 (declare-input a Nfa)\n(declare-input b Nfa)\n\
		 (print (nfa:included? a b))\n(print (get-witness))\n\
		 (print (nfa:included? a a))\n(print (get-witness))\n\
		 (print (nfa:included? a b))\n(print (get-witness))",
		true,
		&[&a, &b],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	// The successful decision between clears the witness, so the remembered one must bring it back.
	assert_eq!(stdout(&output), "false\na\ntrue\nnone\nfalse\na\n");
}

#[test]
fn a_load_of_a_list_mintermizes_the_files_together() {
	let workspace = Workspace::new("load-list");
	workspace.file("a.mata", BITS_A);
	workspace.file("b.mata", BITS_B);
	let script = workspace.file(
		"load.matasc",
		"(define both (nfa:load (list \"a.mata\" \"b.mata\")))\n\
		 (print (list:length both))\n\
		 (print (nfa:intersection-empty? (list:nth both 0) (list:nth both 1)))\n\
		 (print (nfa:intersection-empty? (nfa:load \"a.mata\") (nfa:load \"b.mata\")))\n",
	);
	let output = mata(["script", "run", &script]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	// Loaded separately, each file's one minterm is the same symbol.
	assert_eq!(stdout(&output), "2\ntrue\nfalse\n");
}

// Review of #1039: standard input in loads, the optimizer, DOT ranges, pipelines and input kinds

#[test]
fn a_load_reads_standard_input_for_a_dash() {
	let workspace = Workspace::new("load-stdin");
	for (name, form, expected) in [
		("list.matasc", "(list:length (nfa:load inputs))", "1\n"),
		("one.matasc", "(nfa:number-of-states (nfa:load $1))", "2\n"),
	] {
		let script = workspace.file(name, &format!("(print {form})\n"));
		let output = mata_with_stdin(["script", "run", &script, "-"], NFA);
		assert_eq!(status(&output), 0, "{form}: {}", stderr(&output));
		assert_eq!(stdout(&output), expected, "{form}");
	}
}

#[test]
fn the_optimizer_keeps_a_value_that_a_dead_definition_still_reads() {
	let output = run_script(
		"(set-option :optimize true)\n(define a (nfa:create-empty-string-nfa))\n\
		 (define b (nfa:trim a))\n(define unused (print (nfa:number-of-states b)))",
		true,
		&[],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "1\n");
}

#[test]
fn a_dot_label_expands_each_range_it_lists() {
	let dot = |label: &str| {
		format!(
			"digraph finiteAutomaton {{\nnode [shape=circle];\n0 [shape=doublecircle];\n\
			 0 -> 0 [label=\"{label}\"];\nnode [shape=none, label=\"\"];\ni0 -> 0;\n}}\n"
		)
	};
	let output = dot_to_mata(&dot("[a-c],e"));
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert!(
		stdout(&output).ends_with("q0 a q0\nq0 b q0\nq0 c q0\nq0 e q0\n"),
		"{}",
		stdout(&output)
	);
	let output = dot_to_mata(&dot("[a-b],[x-y]"));
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert!(
		stdout(&output).ends_with("q0 a q0\nq0 b q0\nq0 x q0\nq0 y q0\n"),
		"{}",
		stdout(&output)
	);
	// Mata writes the comma, hyphen and period as one range, and a run of unnamed symbols as numbers.
	for (label, symbols) in [
		("[,-.]", "q0 , q0\nq0 - q0\nq0 . q0\n"),
		("[10-12]", "q0 10 q0\nq0 11 q0\nq0 12 q0\n"),
	] {
		let output = dot_to_mata(&dot(label));
		assert_eq!(status(&output), 0, "{label}: {}", stderr(&output));
		assert!(
			stdout(&output).ends_with(symbols),
			"{label}: {}",
			stdout(&output)
		);
	}
}

#[test]
fn a_pipeline_step_may_apply_a_function_value() {
	let output = run_script("(print (-> 1 ((lambda (x) (+ x 1)))))", true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "2\n");
}

#[test]
fn check_rejects_a_pipeline_step_that_is_not_a_function() {
	let output = mata([
		"script",
		"check",
		"--expression",
		"(define f Int 1)\n(print (-> 2 f))",
	]);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("a pipeline step must be a function"),
		"{}",
		stderr(&output)
	);
	// A value that may be a function is applied, both as a step and as the head of a call.
	let output = run_script(
		"(define (id x) x)\n(define f (Option Function) (id (lambda (x) (+ x 1))))\n\
		 (define g (as (lambda (x) x) (Option (Option Function))))\n\
		 (print (-> 2 f))\n(print (f 3))\n(print (-> 5 g))\n(print (g 6))",
		true,
		&[],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "3\n4\n5\n6\n");
	// Passed as data, it may call itself, so the guarantee goes.
	let output = mata([
		"script",
		"check",
		"--expression",
		"(define g (as (lambda (f x) (f f x)) (Option (Option Function))))\n(g g 0)",
	]);
	assert!(
		stderr(&output).contains("termination: not-guaranteed"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn a_dot_range_of_escaped_names_or_too_many_symbols_is_an_error() {
	let dot = |label: &str| {
		format!(
			"digraph finiteAutomaton {{\nnode [shape=circle];\n0 [shape=doublecircle];\n\
			 0 -> 0 [label=\"{label}\"];\nnode [shape=none, label=\"\"];\ni0 -> 0;\n}}\n"
		)
	};
	// Escaped, `<1>` is a name, not the symbol number 1.
	let output = dot_to_mata(&dot("[\\<1>-\\<3>]"));
	assert_eq!(status(&output), 2, "{}", stdout(&output));
	let output = dot_to_mata(&dot("[0-4000000000]"));
	assert_eq!(status(&output), 2, "{}", stdout(&output));
	assert!(
		stderr(&output).contains("holds more than 1048576 symbols"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn each_section_of_an_input_must_be_the_kind_its_declaration_takes() {
	let workspace = Workspace::new("section-kinds");
	let two = workspace.file("two.mata", &format!("{NFA}{NFA}"));
	let output = run_script(
		"(declare-input a Nfa)\n(declare-input b Nft)\n(print b)",
		true,
		&[&two],
	);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("input 'b': expected an Nft, but the input holds an Nfa"),
		"{}",
		stderr(&output)
	);
	let mixed = workspace.file("mixed.mata", &format!("{NFA}{NFT}"));
	let output = run_script(
		"(declare-input a Nfa)\n(declare-input b Nft)\n\
		 (print (nfa:number-of-states a))\n(print (nft:number-of-states b))",
		true,
		&[&mixed],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "2\n2\n");
	let bits = workspace.file("bits.mata", &format!("{BITS_A}{NFT}"));
	let output = run_script(
		"(declare-input a Nfa)\n(declare-input b Nft)\n(print (nft:number-of-states b))",
		true,
		&[&bits],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "2\n");
}

#[test]
fn a_number_is_the_same_symbol_in_every_section_and_load() {
	let workspace = Workspace::new("numeric-symbols");
	let section = |symbol: &str| NFA.replace(" a ", &format!(" {symbol} "));
	let two = workspace.file("two.mata", &format!("{}{}", section("0"), section("1")));
	let one = workspace.file("one.mata", &section("1"));
	let output = run_script(
		"(declare-input a Nfa)\n(declare-input b Nfa)\n(declare-input c Nfa)\n\
		 (print (nfa:intersection-empty? a b))\n(print (nfa:equivalent? b c))",
		true,
		&[&two, &one],
	);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "true\ntrue\n");
}

#[test]
fn the_benchmark_scripts_of_tests_integration_run() {
	// `tests-integration/scripts/*.matasc` are the Mata Script versions of the C++ benchmark
	// binaries; they run through this binary, so a change of the interpreter or of the script
	// language cannot break them silently.
	let workspace = Workspace::new("benchmark-scripts");
	let script = |name: &str| {
		workspace.file(
			name,
			&std::fs::read_to_string(format!(
				"{}/../../tests-integration/scripts/{name}",
				env!("CARGO_MANIFEST_DIR")
			))
			.expect("a benchmark script"),
		)
	};
	let inclusion = script("automata-inclusion.matasc");
	let filter = script("email-filter.matasc");
	let a = workspace.file("a.mata", NFA);
	let b = workspace.file("b.mata", &NFA.replace(" a ", " b "));
	let output = mata(["script", "run", &inclusion, &a, &b]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	// `(nfa:included? lhs rhs)`: the language of `a` is not included in the language of `b`,
	// which also accepts `b`. The times are not compared; they are on their own lines.
	assert_eq!(
		stdout(&output)
			.lines()
			.map(|line| line.rsplit_once(": ").map_or(line, |(label, _)| label))
			.collect::<Vec<_>>()
			.join("\n"),
		"automata_inclusion_naive\nfalse\nautomata_inclusion_antichain\nfalse"
	);
	let output = mata(["script", "run", &filter, &a, &a, &a, &a, &b]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	// `is_included(automata[4], intersect_aut)` as the C++ benchmark calls it: the language of
	// the four copies of `a` is not included in the language of `b`.
	assert_eq!(
		stdout(&output)
			.lines()
			.map(|line| line.rsplit_once(": ").map_or(line, |(label, _)| label))
			.collect::<Vec<_>>()
			.join("\n"),
		"automata_inclusion_naive\nfalse\nautomata_inclusion_antichain\nfalse"
	);
}

// Review of #1045: robustness

#[test]
fn equal_shared_lists_compare_in_one_walk() {
	// A list that doubles itself at every round once made `=` compare its shared halves again
	// for every element, which took a time that grew exponentially with the rounds.
	let script = "(define (grow acc i) (list acc acc))\n\
		      (define x (list:fold grow (list) (list:range 0 40)))\n\
		      (print (= x x))";
	let output = run_script(script, false, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "true\n");
	// Sharing does not blur the verdicts: a differing element still ends the comparison, and a
	// pair nested past the walk limit is an error rather than a guessed verdict.
	let script = "(define (grow acc i) (list acc acc))\n\
		      (define x (list:fold grow (list 1) (list:range 0 10)))\n\
		      (define y (list:fold grow (list 2) (list:range 0 10)))\n\
		      (print (= x y))";
	let output = run_script(script, false, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "false\n");
	let script = "(define (grow acc i) (list acc acc))\n\
		      (define x (list:fold grow (list) (list:range 0 100001)))\n\
		      (print (= x x))";
	let output = run_script(script, false, &[]);
	assert_eq!(status(&output), 2, "{}", stdout(&output));
	assert!(
		stderr(&output).contains("the values compared nest deeper than 100000"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn sharing_does_not_lift_the_depth_limit_of_a_comparison() {
	// A pair of lists was remembered by identity alone, so a shared list walked first at a
	// shallow level was skipped when it came again deeper, and the order of the elements decided
	// whether the comparison went past the limit.
	for outer in ["(list (list x) x)", "(list x (list x))"] {
		let script = format!(
			"(define (wrap acc i) (list acc))\n\
			 (define x (list:fold wrap (list) (list:range 0 99999)))\n\
			 (define y {outer})\n\
			 (print (= y y))"
		);
		let output = run_script(&script, false, &[]);
		assert_eq!(status(&output), 2, "{outer}: {}", stdout(&output));
		assert!(
			stderr(&output).contains("the values compared nest deeper than 100000"),
			"{outer}: {}",
			stderr(&output)
		);
	}
}

#[test]
fn a_list_renders_on_one_line_whatever_its_elements_hold() {
	// The separator of two elements was read back off the line built so far, so a string ending
	// in `(` swallowed it; a string holding a line break put the list on two lines, and one
	// ending in a line break lost it along with the terminator of its display.
	for (script, expected) in [
		("(print (to-string (list \"(\" \"b\")))", "(( b)\n"),
		("(print (to-string (list \"a\nb\" 2)))", "(a\\nb 2)\n"),
		("(print (to-string (list \"a\n\" 2)))", "(a\\n 2)\n"),
	] {
		let output = run_script(script, false, &[]);
		assert_eq!(status(&output), 0, "{}", stderr(&output));
		assert_eq!(stdout(&output), expected);
	}
}

#[test]
fn the_optimizer_keeps_values_whose_uses_it_could_not_see() {
	// The walk that collects the last use of every name stopped at its depth limit without
	// saying so, so past the limit it removed a definition as dead that a use it never reached
	// still needed.
	let nested = format!("{}a{}", "(let ((y ".repeat(334), ")) y)".repeat(334));
	let script = format!("(define a Int 7)\n(print a)\n(print {nested})");
	let output = run_script(&script, false, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "7\n7\n");
}

/// The `label: value` records of a run, by label.
fn records(text: &str) -> std::collections::HashMap<String, String> {
	text.lines()
		.filter_map(|line| line.split_once(": "))
		.map(|(label, value)| (label.to_owned(), value.to_owned()))
		.collect()
}

#[test]
fn lazy_decisions_on_regexes_agree_with_the_nfa_ones() {
	use std::fmt::Write as _;

	let regexes = [
		"a*",
		"(a|b)*",
		"a(a|b)*b",
		"(ab)*",
		"a*b*",
		"b*a*",
		"(a|b)*b(a|b)",
		"aa*|b",
	];
	let mut script = String::from(
		"(mata-script \"0.1.0\" :requires (lazy))\n(set-option :alphabet \"bytes\")\n",
	);
	for (index, regex) in regexes.iter().enumerate() {
		writeln!(
			script,
			"(define r{index} (nfa:create-from-regex \"{regex}\"))\n(define t{index} (lazy:leaf r{index}))"
		)
		.expect("writing to a String cannot fail");
	}
	for lhs in 0..regexes.len() {
		for rhs in 0..regexes.len() {
			write!(
				script,
				"(check \"included {lhs} {rhs} eager\" (nfa:included? r{lhs} r{rhs}))\n\
				 (check \"included {lhs} {rhs} lazy\" (lazy:included? t{lhs} t{rhs}))\n\
				 (check \"equivalent {lhs} {rhs} eager\" (nfa:equivalent? r{lhs} r{rhs}))\n\
				 (check \"equivalent {lhs} {rhs} lazy\" (lazy:equivalent? t{lhs} t{rhs}))\n\
				 (check \"disjoint {lhs} {rhs} eager\" (nfa:intersection-empty? r{lhs} r{rhs}))\n\
				 (check \"disjoint {lhs} {rhs} lazy\" (lazy:empty? (lazy:intersection t{lhs} t{rhs})))\n"
			)
			.expect("writing to a String cannot fail");
		}
	}
	let output = run_script(&script, true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let records = records(&stdout(&output));
	let mut seen = std::collections::HashSet::new();
	for lhs in 0..regexes.len() {
		for rhs in 0..regexes.len() {
			for decision in ["included", "equivalent", "disjoint"] {
				let eager = &records[&format!("{decision} {lhs} {rhs} eager")];
				let lazy = &records[&format!("{decision} {lhs} {rhs} lazy")];
				assert_eq!(lazy, eager, "{decision} {} {}", regexes[lhs], regexes[rhs]);
				seen.insert((decision, eager.clone()));
			}
		}
	}
	// Every decision is both true and false on some pair, so agreeing is not trivial.
	assert_eq!(seen.len(), 6, "{seen:?}");
}

#[test]
fn a_lazy_witness_is_a_word_the_eager_operations_confirm() {
	let script = "(mata-script \"0.1.0\" :requires (lazy witnesses))\n\
	              (set-option :alphabet \"bytes\")\n\
	              (define smaller (nfa:create-from-regex \"a(a|b)*\"))\n\
	              (define bigger (nfa:create-from-regex \"(a|b)*b\"))\n\
	              (define counterexample (witness (lazy:included? (lazy:leaf smaller) (lazy:leaf bigger))))\n\
	              (assert (nfa:in-language? smaller counterexample))\n\
	              (assert (not (nfa:in-language? bigger counterexample)))\n\
	              (assert (none? (witness (lazy:included? (lazy:leaf (nfa:create-from-regex \"ab\")) (lazy:leaf bigger)))))\n\
	              (assert (none? (lazy:witness (lazy:intersection (lazy:leaf smaller) (lazy:leaf (nfa:create-from-regex \"b*\"))))))\n\
	              (print (lazy:witness (lazy:leaf (nfa:create-from-regex \"ab\"))))";
	let output = run_script(script, true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "a b\n");
}

/// One step of token passing on a line of processes, `t` the process with the token and `n` one without:
/// the token moves one place to the right.
const TOKEN_STEP: &str = "@NFT-explicit\n%Alphabet-auto\n%Initial s0\n%Final s2\n\
	%Levels s0:0 s1:0 s2:0 m0:1 m1:1 m2:1 m3:1\n%LevelsNum 2\n\
	s0 n m0\nm0 n s0\ns0 t m1\nm1 n s1\ns1 n m2\nm2 t s2\ns2 n m3\nm3 n s2\n";

/// A wrong step that copies the token to the right instead of passing it.
const TOKEN_COPY: &str = "@NFT-explicit\n%Alphabet-auto\n%Initial s0\n%Final s2\n\
	%Levels s0:0 s1:0 s2:0 m0:1 m1:1 m2:1 m3:1\n%LevelsNum 2\n\
	s0 n m0\nm0 n s0\ns0 t m1\nm1 t s1\ns1 n m2\nm2 t s2\ns2 n m3\nm3 n s2\n";

#[test]
fn a_token_passing_step_checks_the_same_lazily_and_eagerly() {
	// Regular model checking: "exactly one token" is an inductive invariant of the step and not of the copy.
	let workspace = Workspace::new("lazy-token-passing");
	let step = workspace.file("step.mata", TOKEN_STEP);
	let copy = workspace.file("copy.mata", TOKEN_COPY);
	let script = "(mata-script \"0.1.0\" :requires (lazy transducers witnesses))\n\
	              (set-option :alphabet \"bytes\")\n\
	              (declare-input step Nft)\n\
	              (declare-input copy Nft)\n\
	              (define one-token (nfa:create-from-regex \"n*tn*\"))\n\
	              (define invariant (lazy:leaf one-token))\n\
	              (define (lazy-post (relation Nft)) (lazy:post-image invariant (lazy:leaf relation)))\n\
	              (define (eager-post (relation Nft)) (nft:to-nfa (nft:apply relation one-token)))\n\
	              (check \"step lazy\" (lazy:included? (lazy-post step) invariant))\n\
	              (check \"step eager\" (nfa:included? (eager-post step) one-token))\n\
	              (check \"copy lazy\" (lazy:included? (lazy-post copy) invariant))\n\
	              (check \"copy eager\" (nfa:included? (eager-post copy) one-token))\n\
	              (check \"post\" (nfa:equivalent? (lazy:materialize (lazy-post copy)) (eager-post copy)))\n\
	              (check \"two steps\" (lazy:included? \
	                (lazy:post-image invariant (lazy:compose (lazy:leaf step) (lazy:leaf step))) invariant))\n\
	              (check \"domain\" (lazy:equivalent? (lazy:project (lazy:leaf step) (list 0)) \
	                (lazy:leaf (nft:to-nfa (nft:project-to step (list 0))))))\n\
	              (check \"explicit\" (lazy:equivalent? (lazy:explicit (lazy-post step)) (lazy-post step)))\n\
	              (define bad (witness (lazy:included? (lazy-post copy) invariant)))\n\
	              (assert (nfa:in-language? (eager-post copy) bad))\n\
	              (assert (not (nfa:in-language? one-token bad)))";
	let output = run_script(script, true, &[&step, &copy]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(
		stdout(&output),
		"step lazy: true\nstep eager: true\ncopy lazy: false\ncopy eager: false\npost: true\n\
		 two steps: true\ndomain: true\nexplicit: true\n"
	);
}

/// The directory of the regular model checking examples.
fn rmc_examples() -> String {
	format!("{}/../../examples/rmc", env!("CARGO_MANIFEST_DIR"))
}

const TOKEN_PARAMETERS: [&str; 6] = [
	"--param",
	"initial-regex=tn*",
	"--param",
	"bad-regex=n*tn*",
	"--param",
	"symbols=n t",
];

const BURNS_PARAMETERS: [&str; 6] = [
	"--param",
	"initial-regex=0*",
	"--param",
	"bad-regex=[0-4]*(5[0-4]*)?",
	"--param",
	"symbols=0 1 2 3 4 5",
];

/// The safe configurations are the complement, over valid configurations `s[ifdehro]*`, of the source bad automaton
/// `s[ifdeo]*r[ifdro]*h[ifdero]*`.
const RTL_PARAMETERS: [&str; 6] = [
	"--param",
	"initial-regex=si*",
	"--param",
	concat!(
		"bad-regex=s[ifdeo]*|s[ifdeo]*h[ifdehro]*|s[ifdeo]*r[ifdro]*",
		"|s[ifdeo]*r[ifdro]*e[ifdehro]*",
		"|s[ifdeo]*r[ifdro]*h[ifdero]*h[ifdehro]*"
	),
	"--param",
	"symbols=s i f d e h r o",
];

/// Runs `examples/rmc/armc.matasc` on `system` with the script `parameters` and the `model` parameters and returns
/// the standard output, after checking that it succeeded.
fn run_armc(system: &str, parameters: &[&str], model: [&str; 6]) -> String {
	let examples = rmc_examples();
	let script = format!("{examples}/armc.matasc");
	let input = format!("{examples}/{system}.mata");
	let mut arguments = vec!["script", "run"];
	arguments.extend(parameters);
	arguments.extend(model);
	arguments.extend([script.as_str(), input.as_str()]);
	let output = mata(arguments);
	assert_eq!(status(&output), 0, "{system}: {}", stderr(&output));
	stdout(&output)
}

#[test]
fn the_regular_model_checking_examples_reach_their_verdicts() {
	// `examples/rmc/armc.matasc`: abstraction by `nfa:collapse-by-length` or by predicates, refined when an error
	// is spurious.
	for (system, model, verdict, predicate_verdict) in [
		(
			"token-passing",
			TOKEN_PARAMETERS,
			"safe, length 1",
			"safe, predicate refinements 0",
		),
		(
			"token-copying",
			TOKEN_PARAMETERS,
			"unsafe, steps: 1, length 1",
			"unsafe, steps: 1, predicate refinements 0",
		),
		(
			"burns",
			BURNS_PARAMETERS,
			"safe, length 1",
			"safe, predicate refinements 0",
		),
		(
			"burns-broken",
			BURNS_PARAMETERS,
			"unsafe, steps: 10, length 1",
			"unsafe, steps: 10, predicate refinements 1",
		),
		(
			"rtl",
			RTL_PARAMETERS,
			"safe, length 1",
			"safe, predicate refinements 0",
		),
	] {
		for (abstraction, expected) in [("length", verdict), ("predicates", predicate_verdict)] {
			let abstraction_parameter = format!("abstraction={abstraction}");
			assert_eq!(
				run_armc(system, &["--param", &abstraction_parameter], model),
				format!("{expected}\n"),
				"{system}: {abstraction}"
			);
		}
	}
	assert_eq!(
		run_armc(
			"burns-broken",
			&[
				"--param",
				"abstraction=predicates",
				"--param",
				"verification-direction=backward",
			],
			BURNS_PARAMETERS,
		),
		"unsafe, steps: 10, predicate refinements 3\n",
		"contained predicates still refine backward all-state fingerprints"
	);
	assert_eq!(
		run_armc(
			"rtl",
			&[
				"--param",
				"abstraction=predicates",
				"--param",
				"verification-direction=backward",
			],
			RTL_PARAMETERS,
		),
		"safe, predicate refinements 2\n",
		"contained predicates still refine to a safe backward all-state invariant"
	);
	let invariant = format!("{}/inductive-invariant.matasc", rmc_examples());
	let output = mata(["script", "run", invariant.as_str()]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "no reachable 0: true\n");
}

#[test]
fn whole_language_refinement_escalates_to_state_granularity() {
	// Whole-language refinement switches to state granularity when a counterexample adds no predicate language.
	for (system, direction, model, expected) in [
		(
			"burns-broken",
			"backward",
			BURNS_PARAMETERS,
			"unsafe, steps: 10, predicate refinements 2",
		),
		(
			"rtl",
			"forward",
			RTL_PARAMETERS,
			"safe, predicate refinements 2",
		),
	] {
		let direction_parameter = format!("verification-direction={direction}");
		assert_eq!(
			run_armc(
				system,
				&[
					"--param",
					"abstraction=predicates",
					"--param",
					"predicate-granularity=languages",
					"--param",
					&direction_parameter,
				],
				model,
			),
			format!("{expected}\n"),
			"{system} {direction}"
		);
	}
}

#[test]
fn the_rtl_safety_property_rejects_an_r_then_h_configuration() {
	// `srh` is in the source bad language, so an initial configuration containing it is an immediate error.
	let initial = "initial-regex=si*|srh";
	let model = [
		"--param",
		initial,
		"--param",
		RTL_PARAMETERS[3],
		"--param",
		RTL_PARAMETERS[5],
	];
	for (abstraction, expected) in [
		("length", "unsafe, steps: 0, length 0"),
		("predicates", "unsafe, steps: 0, predicate refinements 0"),
	] {
		let abstraction_parameter = format!("abstraction={abstraction}");
		assert_eq!(
			run_armc("rtl", &["--param", &abstraction_parameter], model),
			format!("{expected}\n"),
			"{abstraction}"
		);
	}
}

#[test]
fn regular_model_checking_runs_more_rounds_than_the_call_depth_limit() {
	// A 9-bit binary counter, least significant bit first, needs 511 abstract rounds to reach all ones.
	let workspace = Workspace::new("armc-counter");
	let counter = workspace.file(
		"counter.mata",
		"@NFT-explicit\n%Alphabet-auto\n%Initial c\n%Final d\n%Levels c:0 d:0 c0:1 c1:1 d0:1 d1:1\n%LevelsNum 2\n\
		 c 1 c1\nc1 0 c\nc 0 c0\nc0 1 d\nd 0 d0\nd0 0 d\nd 1 d1\nd1 1 d\n",
	);
	let script = format!("{}/armc.matasc", rmc_examples());
	let output = mata([
		"script",
		"run",
		"--param",
		"initial-regex=000000000",
		"--param",
		"bad-regex=(0|1)*0(0|1)*",
		"--param",
		"symbols=0 1",
		script.as_str(),
		counter.as_str(),
	]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(stdout(&output), "unsafe, steps: 511, length 8\n");
}

#[test]
fn predicate_seeds_granularity_and_direction_change_the_refinements() {
	// No initial predicates needs a refinement, while transducer guards/actions avoid all refinements on this model.
	for (seed, granularity, expected) in [
		(
			"none",
			"states",
			"unsafe, steps: 10, predicate refinements 4",
		),
		(
			"actions",
			"states",
			"unsafe, steps: 10, predicate refinements 0",
		),
		(
			"adaptive",
			"languages",
			"unsafe, steps: 10, predicate refinements 1",
		),
	] {
		let predicate_seed = format!("predicate-seed={seed}");
		let granularity = format!("predicate-granularity={granularity}");
		let parameters = [
			"--param",
			"abstraction=predicates",
			"--param",
			&predicate_seed,
			"--param",
			&granularity,
		];
		assert_eq!(
			run_armc("burns-broken", &parameters, BURNS_PARAMETERS),
			format!("{expected}\n"),
			"{seed}"
		);
	}
	// Backward verification swaps both the checked languages and the transducer direction.
	for (abstraction, expected) in [
		("length", "safe, length 1"),
		("predicates", "safe, predicate refinements 1"),
	] {
		let mode = format!("abstraction={abstraction}");
		let parameters = [
			"--param",
			"verification-direction=backward",
			"--param",
			&mode,
		];
		assert_eq!(
			run_armc("burns", &parameters, BURNS_PARAMETERS),
			format!("{expected}\n"),
			"{abstraction}"
		);
	}
}

#[test]
fn instrumented_regular_model_checking_reports_every_phase() {
	let text = run_armc(
		"token-copying",
		&["--param", "instrument=true"],
		TOKEN_PARAMETERS,
	);
	assert!(text.ends_with("unsafe, steps: 1, length 1\n"), "{text}");
	let records = records(&text);
	for label in [
		"armc.n1.initial-collapse",
		"armc.n1.r0.post",
		"armc.n1.r0.collapse",
		"armc.n1.r0.inclusion",
		"armc.n1.r0.round",
		"armc.n1.r1.pre-0",
		"armc.n1.r1.backtrack",
	] {
		assert!(records[label].parse::<f64>().is_ok(), "{label}: {text}");
	}
	for counter in [
		"explored",
		"pruned",
		"macrostates",
		"dropped",
		"explicit",
		"explicit-states",
		"explicit-transitions",
	] {
		let label = format!("armc.n1.r1.bad.{counter}");
		assert!(records[&label].parse::<usize>().is_ok(), "{label}: {text}");
	}

	// The default 32-state threshold fires on Burns, rather than only adding unused configuration.
	let text = run_armc("burns", &["--param", "instrument=true"], BURNS_PARAMETERS);
	assert!(text.ends_with("safe, length 1\n"), "{text}");
	assert!(
		self::records(&text)
			.keys()
			.any(|label| label.ends_with(".reduction")),
		"{text}"
	);
}

#[test]
fn a_lazy_complement_is_taken_over_the_alphabet_of_the_query() {
	let script = "(mata-script \"0.1.0\" :requires (lazy))\n\
	              (set-option :alphabet \"bytes\")\n\
	              (define all (lazy:complement (lazy:leaf (nfa:create-from-regex \"(a|b)*\"))))\n\
	              (check \"over a b\" (lazy:empty? all :alphabet \"a b\"))\n\
	              (check \"over a b c\" (lazy:empty? all :alphabet \"a b c\"))\n\
	              (check \"leaf over a b c\" (lazy:empty? (lazy:complement \
	                (lazy:leaf (nfa:create-from-regex \"(a|b)*\") :alphabet \"a b c\"))))\n\
	              (print (lazy:witness all :alphabet \"c\"))";
	let output = run_script(script, true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(
		stdout(&output),
		"over a b: true\nover a b c: false\nleaf over a b c: false\nc\n"
	);
}

#[test]
fn lazy_stats_prints_the_records_of_one_check() {
	let script = "(mata-script \"0.1.0\" :requires (lazy))\n\
	              (define a (lazy:leaf (nfa:create-from-regex \"a*\")))\n\
	              (print (lazy:stats \"inclusion\" (lazy:included? a a)))";
	let output = run_script(script, true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let text = stdout(&output);
	let records = records(&text);
	for name in [
		"explored",
		"pruned",
		"macrostates",
		"dropped",
		"explicit",
		"explicit-states",
		"explicit-transitions",
	] {
		let value = &records[&format!("inclusion.{name}")];
		assert!(value.parse::<usize>().is_ok(), "{name}: {value}");
	}
	assert_ne!(records["inclusion.explored"], "0", "{text}");
	assert!(text.ends_with("true\n"), "{text}");
}

#[test]
fn lazy_plans_policies_and_json_round_trips_preserve_the_answer() {
	let script = "(mata-script \"0.1.0\" :requires (lazy))\n\
	              (set-option :alphabet \"bytes\")\n\
	              (define (leaf regex) (lazy:leaf (nfa:create-from-regex regex)))\n\
	              (define a (leaf \"a*\"))\n\
	              (define b (leaf \"a(a|b)*\"))\n\
	              (define a-and-b (lazy:intersection a b))\n\
	              (define a-and-b-and-c (lazy:intersection a-and-b (leaf \"a*\")))\n\
	              (lazy:annotate a-and-b :eval \"eager\" :max-states 100)\n\
	              (lazy:annotate a-and-b-and-c :order \"swapped\")\n\
	              (check \"annotated\" (lazy:empty? a-and-b-and-c))\n\
	              (check \"external\" (lazy:empty? a-and-b-and-c :plan (lazy:plan)))\n\
	              (check \"all lazy\" (lazy:empty? a-and-b-and-c :policy \"lazy\"))\n\
	              (check \"all eager\" (lazy:empty? a-and-b-and-c :policy \"eager\"))\n\
	              (check \"heuristic\" (lazy:empty? a-and-b-and-c :policy \"heuristic\" :heuristic-max-states 64))\n\
	              (check \"portfolio\" (lazy:empty? a-and-b-and-c :policy \"portfolio\"))\n\
	              (print (lazy:stats \"annotated\" (lazy:empty? a-and-b-and-c)))\n\
	              (print (lazy:stats \"external\" (lazy:empty? a-and-b-and-c :plan (lazy:plan))))\n\
	              (print (lazy:stats \"all lazy\" (lazy:empty? a-and-b-and-c :policy \"lazy\")))\n\
	              (print (lazy:stats \"all eager\" (lazy:empty? a-and-b-and-c :policy \"eager\")))\n\
	              (print (lazy:stats \"heuristic\" (lazy:empty? a-and-b-and-c :policy \"heuristic\" :heuristic-max-states 64)))\n\
	              (print (lazy:stats \"portfolio\" (lazy:empty? a-and-b-and-c :policy \"portfolio\")))\n\
	              (print (lazy:plan))\n\
	              (print (lazy:view a-and-b-and-c))";
	let output = run_script(script, true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	let text = stdout(&output);
	for answer in [
		"annotated: false",
		"external: false",
		"all lazy: false",
		"all eager: false",
		"heuristic: false",
		"portfolio: false",
	] {
		assert!(text.contains(answer), "{text}");
	}
	let records = records(&text);
	for label in ["annotated", "external", "heuristic"] {
		assert_eq!(records[&format!("{label}.explicit")], "1", "{text}");
	}
	assert_eq!(records["all lazy.explicit"], "0", "{text}");
	assert_eq!(records["all eager.explicit"], "2", "{text}");
	assert!(
		["0", "1", "2"].contains(&records["portfolio.plan"].as_str()),
		"{text}"
	);
	// Only a portfolio has a plan that answered.
	assert!(!records.contains_key("all eager.plan"), "{text}");
	for fragment in [
		"\"swapped\"",
		"\"eager\"",
		"\"max_states\": 100",
		"\"fan_out\"",
		"\"tape_alphabet_sizes\"",
	] {
		assert!(text.contains(fragment), "{fragment}: {text}");
	}
}

#[test]
fn a_lazy_query_past_its_limit_is_an_error() {
	// Words with an `a` three places before the end, intersected with the same for `b`: the subset
	// construction needs more than two macrostates.
	let script = "(lazy:empty? (lazy:intersection \
	              (lazy:leaf (nfa:create-from-regex \"(a|b)*a(a|b)(a|b)\")) \
	              (lazy:leaf (nfa:create-from-regex \"(a|b)*b(a|b)(a|b)\"))) :max-states 2)";
	let output = run_script(script, true, &[]);
	assert_eq!(status(&output), 2, "{}", stdout(&output));
	assert!(
		stderr(&output).contains("more than 2 macrostates"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn lazy_closures_prefixes_and_bounded_searches_work_from_a_script() {
	let script = "(mata-script \"0.1.0\" :requires (lazy))\n\
	              (set-option :alphabet \"bytes\")\n\
	              (define (leaf regex) (lazy:leaf (nfa:create-from-regex regex)))\n\
	              (check \"prefixes\" (lazy:equivalent? (lazy:prefixes (leaf \"ab\")) (leaf \"|a|ab\")))\n\
	              (check \"constant padding\" (lazy:equivalent? (lazy:pad-closure (leaf \"ab0\") (symbol \"0\")) (leaf \"ab0?\")))\n\
	              (check \"any padding\" (lazy:equivalent? (lazy:pad-closure (leaf \"aab\") dont-care) (leaf \"|a|aa|aab\")))\n\
	              (check \"last padding\" (lazy:equivalent? (lazy:pad-closure (leaf \"abb\")) (leaf \"ab|abb\")))\n\
	              (check \"too short\" (lazy:empty-within? (leaf \"aaaa\") :max-length 3))\n\
	              (check \"long enough\" (lazy:empty? (leaf \"aaaa\") :max-length 4))\n\
	              (print (lazy:witness (lazy:union (leaf \"aaa\") (leaf \"a\")) :shortest true))";
	let output = run_script(script, true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(
		stdout(&output),
		"prefixes: true\nconstant padding: true\nany padding: true\nlast padding: true\n\
		 too short: true\nlong enough: false\na\n"
	);
}

#[test]
fn ws1s_formulae_are_parsed_and_decided_from_a_script() {
	let script = "(check \"valid\" (ws1s:valid? \"(x = y + 1 & y = z + 1) => x = z + 2\"))\n\
	              (check \"invalid\" (ws1s:valid? \"x < y | y + 2 < x\"))\n\
	              (check \"satisfiable\" (ws1s:satisfiable? \"ex1 x: x = 3\"))\n\
	              (check \"unsatisfiable\" (ws1s:satisfiable? \"x in empty\"))";
	let output = run_script(script, true, &[]);
	assert_eq!(status(&output), 0, "{}", stderr(&output));
	assert_eq!(
		stdout(&output),
		"valid: true\ninvalid: false\nsatisfiable: true\nunsatisfiable: false\n"
	);
}

#[test]
fn a_ws1s_syntax_error_is_reported() {
	let output = run_script("(ws1s:valid? \"ex1 x: \")", true, &[]);
	assert_eq!(status(&output), 2);
	assert!(stderr(&output).contains("at byte"));
}

#[test]
fn lazy_operands_are_checked_before_the_script_runs() {
	let script = "(mata-script \"0.1.0\" :requires (lazy))\n\
	              (define a (nfa:create-from-regex \"a*\"))\n\
	              (print \"ran\")\n\
	              (define u (lazy:union (lazy:leaf a) a))\n\
	              (lazy:stats \"x\" (nfa:included? a a))\n\
	              (nfa:included? (lazy:leaf a) a)";
	let output = run_script(script, true, &[]);
	assert_eq!(status(&output), 2);
	assert_eq!(stdout(&output), "");
	let errors = stderr(&output);
	for message in [
		"argument 2 of 'lazy:union' must be Term, found Nfa",
		"lazy:stats applies to an application of lazy:empty?",
		"argument 1 of 'nfa:included?' must be Nfa, found Term",
	] {
		assert!(errors.contains(message), "{message}: {errors}");
	}
}

#[test]
fn lazy_operands_of_the_wrong_arity_are_an_error_at_run_time() {
	let script = "(lazy:intersection (lazy:leaf (nfa:create-from-regex \"a\")) \
	              (lazy:leaf (nft:create-sigma-star-nft 2)))";
	let output = run_script(script, true, &[]);
	assert_eq!(status(&output), 2);
	assert!(
		stderr(&output).contains("intersection expects arity 1, found 2"),
		"{}",
		stderr(&output)
	);
}

#[test]
fn formats_lists_the_lazy_feature_and_operations() {
	let text = stdout(&mata(["formats"]));
	assert!(text.contains("feature lazy implemented\n"), "{text}");
	assert!(
		text.contains("operation lazy:intersection (2 or more operands)\n"),
		"{text}"
	);
	assert!(
		text.contains("operation lazy:included? (2 operands)\n"),
		"{text}"
	);
}
