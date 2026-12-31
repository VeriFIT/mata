//! Solvers that are programs of their own. This file finds one, runs it on a formula and reads its answer.

use std::cell::RefCell;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::{self, File};
use std::io::{
    self, BufRead as _, BufReader, BufWriter, Read as _, Seek as _, SeekFrom, Write as _,
};
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::os::unix::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::str;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use rustix::fs::Access;
use rustix::io::Errno;
use thiserror::Error;

use crate::formula::{Formula, Literal, Logic, Model};

/// How much of the output of a solver is shown in an error message.
const MAX_EXCERPT_LEN: u64 = 1000;

/// How much of a help text is read.
const MAX_HELP_LEN: u64 = 1 << 20;

/// How long a line of the output may be, beside [`MAX_LITERAL_LEN`] bytes for each variable.
const MAX_LINE_LEN: u64 = 1 << 20;

/// More than a literal takes in a line, with a space.
const MAX_LITERAL_LEN: u64 = 16;

/// `DepQBF` with Nenofex needs this option to print a model. Other versions do not know it.
const NO_NENOFEX: &str = "--no-dynamic-nenofex";

/// The longest pause between two looks at a program with a time limit.
const MAX_PAUSE: Duration = Duration::from_millis(50);

/// Where a command comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Origin {
    /// The caller.
    Caller,
    /// The environment variable for solvers of this logic.
    Environment(Logic),
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Origin::Caller => f.write_str(r#"given by the "solver" parameter"#),
            Origin::Environment(logic) => {
                write!(f, "given by the environment variable {}", variable(*logic))
            }
        }
    }
}

/// Why the output of a solver is no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Problem {
    /// A signal with this number killed the solver.
    Killed(i32),
    /// The solver was killed since it took longer than this.
    TimeLimit(Duration),
    /// The solver gave up.
    Undecided,
    /// This was printed instead of a literal of the formula.
    NotALiteral(String),
    /// A line has more bytes than this, which is enough for the values of all variables.
    LongLine(u64),
    /// There is no result, neither in the output nor as the exit code, which can be unknown.
    NoResult(Option<i32>),
    /// The formula is satisfiable, but there are no values of variables.
    NoModel(Logic),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Killed(signal) => write!(f, "was terminated by signal {signal}."),
            Problem::TimeLimit(limit) => write!(f, "did not finish within {limit:?}."),
            Problem::Undecided => f.write_str("did not decide the formula."),
            Problem::NotALiteral(token) => write!(f, "printed an unexpected value '{token}'."),
            Problem::LongLine(max_len) => {
                write!(f, "printed a line with more than {max_len} bytes.")
            }
            Problem::NoResult(None) => f.write_str("did not report a result."),
            Problem::NoResult(Some(code)) => {
                write!(f, "exited with code {code} without reporting a result.")
            }
            Problem::NoModel(logic) => {
                f.write_str("found the formula satisfiable but did not print ")?;
                f.write_str(match logic {
                    Logic::Sat => r#"a model ("v" lines)."#,
                    Logic::Qbf => {
                        "the values of the outermost existential variables (\"V\" lines); QBF solvers usually need an \
                        option such as --qdo for that."
                    }
                })
            }
        }
    }
}

/// A solver that cannot be run or did not decide a formula.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum SolverError {
    /// A command in which a quoted part does not end.
    #[error("The solver command '{command}' has an unterminated quote.")]
    UnterminatedQuote {
        /// The command.
        command: String,
    },
    /// A command without a program.
    #[error("The {logic} solver {origin} is empty.")]
    EmptyCommand {
        /// What the solver is for.
        logic: Logic,
        /// Where the command comes from.
        origin: Origin,
    },
    /// A command whose program is not in `PATH` or not executable.
    #[error("The {logic} solver '{program}' {origin} cannot be found or is not executable.")]
    NotExecutable {
        /// What the solver is for.
        logic: Logic,
        /// The program.
        program: String,
        /// Where the command comes from.
        origin: Origin,
    },
    /// No solver is given, and none of the known ones is in `PATH`.
    #[error(
        "No {logic} solver found. Install one of {}, or give the command running a solver by the environment variable \
        {} or by the \"solver\" parameter.",
        known_names(*.logic),
        variable(*.logic)
    )]
    NoneInstalled {
        /// What the solver is for.
        logic: Logic,
    },
    /// The system does not start the program.
    #[error("Cannot run the solver '{program}': {source}.")]
    NotStarted {
        /// The program.
        program: String,
        /// Why.
        source: io::Error,
    },
    /// A temporary file or the wait for the solver failed.
    #[error("{action}: {source}")]
    System {
        /// What failed.
        action: &'static str,
        /// Why.
        source: io::Error,
    },
    /// The solver ran without a result.
    #[error("The solver '{program}' {problem}{output}")]
    NoAnswer {
        /// The program.
        program: String,
        /// What was wrong.
        problem: Problem,
        /// The end of the output, as a sentence.
        output: String,
    },
}

impl SolverError {
    /// Whether there was no solver to run.
    #[must_use]
    pub fn is_missing_solver(&self) -> bool {
        !matches!(
            self,
            SolverError::System { .. } | SolverError::NoAnswer { .. }
        )
    }
}

/// Whether the `DepQBF` at a path knows an option. To ask it takes as long as to solve a small formula.
#[derive(Debug)]
struct Probe {
    program: PathBuf,
    modified: SystemTime,
    has_option: bool,
}

/// A program that has ended.
#[derive(Debug)]
struct Finished {
    /// Unknown if this process does not wait for its children, so that the system forgets how they ended.
    status: Option<ExitStatus>,
    /// All that the program printed, also as errors.
    output: File,
}

impl Finished {
    /// The signal that killed the program.
    fn signal(&self) -> Option<i32> {
        self.status.and_then(|status| status.signal())
    }

    fn code(&self) -> Option<i32> {
        self.status.and_then(|status| status.code())
    }
}

/// A solver to run on a file with a formula.
///
/// The solver gets the file as its last argument. It prints its answer in the format of the SAT competitions or, for
/// [`Qbf`](Logic::Qbf), in the QDIMACS output format with the values of the outermost variables. The models of a
/// formula for a deterministic automaton can be large, so the output is read line by line. A line that is far longer
/// than a model needs is an error. The errors show the end of the output.
///
/// Only the program itself is killed when the time is over. A script around a solver has to start it with `exec`.
///
/// ```
/// use std::time::Duration;
///
/// use mata_core::Nfa;
/// use mata_sat_minimization::{ExternalSolver, Goal, minimize};
///
/// // The words a and b, with four states where two are enough.
/// let nfa = Nfa::from_word(b"a") | &Nfa::from_word(b"b");
///
/// let goal = Goal::NfaBySat;
/// let solver = match ExternalSolver::from_environment(goal.logic(), Some(Duration::from_secs(60))) {
///     Err(error) if error.is_missing_solver() => return Ok(()),
///     solver => solver?,
/// };
///
/// let smallest = minimize(&nfa, goal, |formula| Ok(solver.solve(formula)?))?;
/// assert_eq!(smallest.num_states(), 2);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug)]
pub struct ExternalSolver {
    logic: Logic,
    program: PathBuf,
    arguments: Vec<OsString>,
    time_limit: Option<Duration>,
}

impl ExternalSolver {
    /// The solver that `command` starts, a program and its arguments with white space between them. Single or double
    /// quotes keep a part with white space together, and there are no escapes.
    ///
    /// # Errors
    ///
    /// A [`SolverError`] if the command has no program that can be run.
    pub fn from_command(
        logic: Logic,
        command: impl AsRef<OsStr>,
        time_limit: Option<Duration>,
    ) -> Result<ExternalSolver, SolverError> {
        ExternalSolver::parse(logic, command.as_ref(), Origin::Caller, time_limit)
    }

    /// The solver in the environment variable `MATA_SAT_SOLVER` or `MATA_QBF_SOLVER`. Without it, the first of these
    /// that is in `PATH`.
    ///
    /// - For SAT, they are `cadical`, `kissat`, `cryptominisat5` and `picosat`.
    /// - For QBF, they are `depqbf` and `caqe`.
    ///
    /// # Errors
    ///
    /// A [`SolverError`] if the variable has no program that can be run or no solver is found.
    pub fn from_environment(
        logic: Logic,
        time_limit: Option<Duration>,
    ) -> Result<ExternalSolver, SolverError> {
        if let Some(command) = env::var_os(variable(logic))
            && !command.is_empty()
        {
            return ExternalSolver::parse(logic, &command, Origin::Environment(logic), time_limit);
        }

        let (program, arguments) = known_solvers(logic)
            .iter()
            .find_map(|(name, arguments)| Some((find_executable(name.as_ref())?, arguments)))
            .ok_or(SolverError::NoneInstalled { logic })?;

        ExternalSolver {
            logic,
            program,
            arguments: arguments.iter().map(OsString::from).collect(),
            time_limit,
        }
        .with_model_option()
    }

    fn parse(
        logic: Logic,
        command: &OsStr,
        origin: Origin,
        time_limit: Option<Duration>,
    ) -> Result<ExternalSolver, SolverError> {
        let mut arguments = split_command(command)?.into_iter();
        let program = arguments
            .next()
            .ok_or(SolverError::EmptyCommand { logic, origin })?;

        let Some(found) = find_executable(&program) else {
            return Err(SolverError::NotExecutable {
                logic,
                program: program.to_string_lossy().into_owned(),
                origin,
            });
        };

        ExternalSolver {
            logic,
            program: found,
            arguments: arguments.collect(),
            time_limit,
        }
        .with_model_option()
    }

    /// Adds the option that a new `DepQBF` needs to print a model.
    fn with_model_option(mut self) -> Result<ExternalSolver, SolverError> {
        thread_local! {
            static LAST: RefCell<Option<Probe>> = const { RefCell::new(None) };
        }

        if self.logic == Logic::Sat
            || self.program.file_name() != Some("depqbf".as_ref())
            || self.arguments.iter().any(|argument| argument == NO_NENOFEX)
        {
            return Ok(self);
        }

        // Another program can come to the same place, so its time of change has to be the same too.
        let modified = fs::metadata(&self.program).and_then(|metadata| metadata.modified());
        let known = LAST.with_borrow(|last| {
            last.as_ref()
                .filter(|last| last.program == self.program)
                .filter(|last| modified.as_ref().is_ok_and(|time| *time == last.modified))
                .map(|last| last.has_option)
        });

        let has_option = if let Some(has_option) = known {
            has_option
        } else {
            let help = run(&self.program, &["--help"], self.time_limit)?;

            // A script around the solver can fail without its other arguments.
            if help.signal().is_some() {
                return Ok(self);
            }

            let has_option = has_option(&help.output)
                .map_err(system_error("cannot read the output of the solver"))?;

            if let Ok(modified) = modified {
                LAST.set(Some(Probe {
                    program: self.program.clone(),
                    modified,
                    has_option,
                }));
            }

            has_option
        };

        if has_option {
            self.arguments.push(NO_NENOFEX.into());
        }

        Ok(self)
    }

    /// A model of `formula`, or `None` if there is none.
    ///
    /// # Errors
    ///
    /// A [`SolverError`] if the solver cannot be run or does not decide the formula.
    pub fn solve(&self, formula: &Formula) -> Result<Option<Model>, SolverError> {
        let file = self
            .write(formula)
            .map_err(system_error("Cannot write the formula for the solver"))?;

        let arguments: Vec<&OsStr> = self
            .arguments
            .iter()
            .map(OsString::as_os_str)
            .chain([file.path().as_os_str()])
            .collect();

        let finished = run(&self.program, &arguments, self.time_limit)?;

        if let Some(signal) = finished.signal() {
            return Err(no_answer(
                &self.program,
                Problem::Killed(signal),
                &finished.output,
            ));
        }

        self.read_answer(&finished, formula.num_variables())
    }

    fn write(&self, formula: &Formula) -> io::Result<tempfile::NamedTempFile> {
        let file = tempfile::Builder::new()
            .prefix("mata-solver-")
            .suffix(match self.logic {
                Logic::Sat => ".cnf",
                Logic::Qbf => ".qdimacs",
            })
            .tempfile()?;

        let mut output = BufWriter::new(file.as_file());
        write!(output, "{formula}")?;
        output.flush()?;
        drop(output);

        Ok(file)
    }

    fn read_answer(
        &self,
        finished: &Finished,
        num_variables: usize,
    ) -> Result<Option<Model>, SolverError> {
        let failed = |problem| no_answer(&self.program, problem, &finished.output);

        let mut is_satisfiable = None;
        let mut model = None;
        let mut output = BufReader::new(&finished.output);
        let mut line = Vec::new();
        let max_len = MAX_LINE_LEN + MAX_LITERAL_LEN * num_variables as u64;
        let mut read_line = |line: &mut Vec<u8>| {
            let mut output = output.by_ref().take(max_len + 1);
            let read = output.read_until(b'\n', line);

            read.map_err(system_error("cannot read the output of the solver"))
        };

        while read_line(&mut line)? > 0 {
            if line.len() as u64 > max_len {
                return Err(failed(Problem::LongLine(max_len)));
            }

            let mut tokens = line
                .split(|&byte| is_space(byte))
                .filter(|token| !token.is_empty());

            match tokens.next() {
                // `s SATISFIABLE` or, in the QDIMACS format, `s cnf 1` and the size of the formula.
                Some(b"s") => {
                    is_satisfiable = match tokens.find(|token| token != b"cnf") {
                        Some(b"SATISFIABLE" | b"1") => Some(true),
                        Some(b"UNSATISFIABLE" | b"0") => Some(false),
                        _ => return Err(failed(Problem::Undecided)),
                    };
                }
                Some(tag) if tag == b"v" || tag == b"V" && self.logic == Logic::Qbf => {
                    let model = model.get_or_insert_with(Model::default);

                    for token in tokens {
                        let number = str::from_utf8(token)
                            .ok()
                            .and_then(|token| token.parse::<i32>().ok())
                            .filter(|number| number.unsigned_abs() as usize <= num_variables)
                            .ok_or_else(|| {
                                let token = String::from_utf8_lossy(token).into_owned();
                                failed(Problem::NotALiteral(token))
                            })?;

                        model.extend(Literal::new(number));
                    }
                }
                _ => {}
            }

            line.clear();
        }

        // Most solvers also report the result by the exit code.
        let code = finished.code();
        let is_satisfiable = is_satisfiable
            .or(match code {
                Some(10) => Some(true),
                Some(20) => Some(false),
                _ => None,
            })
            .ok_or_else(|| failed(Problem::NoResult(code)))?;

        if is_satisfiable && model.is_none() {
            return Err(failed(Problem::NoModel(self.logic)));
        }

        Ok(model.filter(|_| is_satisfiable))
    }
}

/// Whether `byte` is a white space of ASCII, with the vertical tab.
const fn is_space(byte: u8) -> bool {
    byte.is_ascii_whitespace() || byte == b'\x0B'
}

/// Makes the error for an `action` of the system that failed.
fn system_error(action: &'static str) -> impl FnOnce(io::Error) -> SolverError {
    move |source| SolverError::System { action, source }
}

/// The error for a solver that ended or was killed without an answer.
fn no_answer(program: &Path, problem: Problem, output: &File) -> SolverError {
    SolverError::NoAnswer {
        program: program.to_string_lossy().into_owned(),
        problem,
        output: excerpt(output)
            .unwrap_or_else(|error| format!(" Its output cannot be read: {error}.")),
    }
}

/// Whether a help text mentions the option.
fn has_option(help: &File) -> io::Result<bool> {
    let mut text = Vec::new();
    help.take(MAX_HELP_LEN).read_to_end(&mut text)?;

    Ok(memchr::memmem::find(&text, NO_NENOFEX.as_bytes()).is_some())
}

fn variable(logic: Logic) -> &'static str {
    match logic {
        Logic::Sat => "MATA_SAT_SOLVER",
        Logic::Qbf => "MATA_QBF_SOLVER",
    }
}

/// The solvers to look for, with the arguments that they need.
fn known_solvers(logic: Logic) -> &'static [(&'static str, &'static [&'static str])] {
    match logic {
        Logic::Sat => &[
            ("cadical", &["-q"]),
            ("kissat", &["-q"]),
            ("cryptominisat5", &["--verb", "0"]),
            ("picosat", &[]),
        ],
        Logic::Qbf => &[("depqbf", &["--qdo"]), ("caqe", &["--qdo"])],
    }
}

fn known_names(logic: Logic) -> String {
    let names: Vec<&str> = known_solvers(logic).iter().map(|&(name, _)| name).collect();
    names.join(", ")
}

/// The program `name` if it is a path, or else the one in the first directory of `PATH` that has it.
fn find_executable(name: &OsStr) -> Option<PathBuf> {
    let is_executable =
        |path: &Path| path.is_file() && rustix::fs::access(path, Access::EXEC_OK).is_ok();

    if name.as_bytes().contains(&b'/') {
        return Some(PathBuf::from(name)).filter(|path| is_executable(path));
    }

    // An empty entry would be the current directory, where anybody could have put the program.
    env::split_paths(&env::var_os("PATH")?)
        .filter(|directory| !directory.as_os_str().is_empty())
        .map(|directory| directory.join(name))
        .find(|path| is_executable(path))
}

fn split_command(command: &OsStr) -> Result<Vec<OsString>, SolverError> {
    let mut arguments = Vec::new();
    let mut argument: Option<Vec<u8>> = None;
    let mut quote = None;

    for &byte in command.as_bytes() {
        if quote == Some(byte) {
            quote = None;
        } else if quote.is_none() && matches!(byte, b'\'' | b'"') {
            quote = Some(byte);
            argument.get_or_insert_default();
        } else if quote.is_none() && is_space(byte) {
            arguments.extend(argument.take());
        } else {
            argument.get_or_insert_default().push(byte);
        }
    }

    if quote.is_some() {
        return Err(SolverError::UnterminatedQuote {
            command: command.to_string_lossy().into_owned(),
        });
    }

    arguments.extend(argument);

    Ok(arguments.into_iter().map(OsString::from_vec).collect())
}

/// The last lines of the output as a sentence for an error message.
fn excerpt(mut output: &File) -> io::Result<String> {
    let len = output.seek(SeekFrom::End(0))?;
    output.seek(SeekFrom::Start(len.saturating_sub(MAX_EXCERPT_LEN)))?;

    let mut tail = Vec::new();
    output.take(MAX_EXCERPT_LEN).read_to_end(&mut tail)?;

    if tail.trim_ascii().is_empty() {
        return Ok(" The solver printed nothing.".to_owned());
    }

    if len <= MAX_EXCERPT_LEN {
        return Ok(format!(
            " The solver printed:\n{}",
            String::from_utf8_lossy(&tail)
        ));
    }

    // The first line has lost its start. It is only shown if there is no other one.
    let lines = memchr::memchr(b'\n', &tail)
        .map(|end| &tail[end + 1..])
        .filter(|lines| !lines.trim_ascii().is_empty())
        .unwrap_or(&tail);

    Ok(format!(
        " The solver printed:\n...\n{}",
        String::from_utf8_lossy(lines)
    ))
}

/// Runs a program to its end.
///
/// Its output goes to a file. The end of a pipe would not come while a child of the program has it open.
fn run(
    program: &Path,
    arguments: &[impl AsRef<OsStr>],
    time_limit: Option<Duration>,
) -> Result<Finished, SolverError> {
    let prepare = || {
        let file = tempfile::NamedTempFile::with_prefix("mata-solver-")?;
        let output = file.reopen()?;

        Ok((output.try_clone()?, output, file.into_file()))
    };
    let (errors, output, file) = prepare().map_err(system_error(
        "cannot create a file for the output of the solver",
    ))?;

    let mut command = Command::new(program);
    command
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(errors);

    let mut child = command.spawn().map_err(|source| SolverError::NotStarted {
        program: program.to_string_lossy().into_owned(),
        source,
    })?;

    let ended = match time_limit {
        None => child.wait(),
        Some(limit) => wait_for(&mut child, limit),
    };

    let status = match (ended, time_limit) {
        (Ok(status), _) => Some(status),
        (Err(error), _) if error.raw_os_error() == Some(Errno::CHILD.raw_os_error()) => None,
        (Err(error), Some(limit)) if error.kind() == io::ErrorKind::TimedOut => {
            return Err(no_answer(program, Problem::TimeLimit(limit), &file));
        }
        (Err(source), _) => {
            return Err(SolverError::System {
                action: "cannot wait for the solver to finish",
                source,
            });
        }
    };

    Ok(Finished {
        status,
        output: file,
    })
}

/// Waits for the end of `child`, which is killed after `limit`.
fn wait_for(child: &mut Child, limit: Duration) -> io::Result<ExitStatus> {
    let start = Instant::now();
    let mut pause = Duration::from_millis(1);

    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }

        let left = limit.saturating_sub(start.elapsed());

        if left.is_zero() {
            child.kill()?;
            child.wait().ok();

            return Err(io::ErrorKind::TimedOut.into());
        }

        thread::sleep(pause.min(left));
        pause = MAX_PAUSE.min(2 * pause);
    }
}
