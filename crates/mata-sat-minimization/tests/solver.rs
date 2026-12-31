//! Shell scripts in the place of SAT and QBF solvers.

#![cfg(all(unix, not(target_os = "emscripten")))]

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use std::{env, fs};

use mata_sat_minimization::{
    ExternalSolver, Formula, Goal, Logic, Model, Samples, SolverError, Verdict, find_smaller,
};
use tempfile::TempDir;

/// An executable script in a directory of its own, whose path has a space.
struct Script {
    directory: TempDir,
    path: PathBuf,
}

impl Script {
    fn new(name: &str, text: &str) -> Script {
        let directory = TempDir::with_prefix("mata solver ").unwrap();
        let path = directory.path().join(name);
        let script = Script { directory, path };
        script.write(&format!("#!/bin/sh\n{text}\n"));

        script
    }

    /// Another process writes the script, since a file that this one still writes to cannot be run, and a child of
    /// another test may have a copy of its descriptor for a moment.
    fn write(&self, text: &str) {
        let source = self.directory.path().join("source");
        fs::write(&source, text).unwrap();
        let status = Command::new("install")
            .args(["-m", "700"])
            .args([&source, &self.path])
            .status()
            .unwrap();

        assert!(status.success());
    }

    fn command(&self) -> OsString {
        let mut command = OsString::from("'");
        command.push(&self.path);
        command.push("'");

        command
    }

    fn solver(&self, logic: Logic) -> ExternalSolver {
        ExternalSolver::from_command(logic, self.command(), None).unwrap()
    }
}

/// The formula for two states of an automaton with one symbol and no samples.
fn formula(logic: Logic) -> Formula {
    let goal = match logic {
        Logic::Sat => Goal::NfaBySat,
        Logic::Qbf => Goal::NfaByQbf,
    };

    let mut last = None;

    find_smaller(
        goal,
        3,
        1,
        Samples::default(),
        |formula| {
            last = Some(formula.clone());
            Ok(None)
        },
        |_| Verdict::Equal,
    )
    .unwrap();

    last.unwrap()
}

fn answer(logic: Logic, script: &str) -> Result<Option<Model>, SolverError> {
    Script::new("solver", script)
        .solver(logic)
        .solve(&formula(logic))
}

fn model(literals: &[i32]) -> Model {
    literals
        .iter()
        .filter_map(|&number| mata_sat_minimization::Literal::new(number))
        .collect()
}

#[test]
fn answers() {
    for (logic, script, expected) in [
        (Logic::Sat, "echo 's UNSATISFIABLE'; exit 20", None),
        (Logic::Sat, "exit 20", None),
        (Logic::Qbf, "echo 's cnf 0 10 20'", None),
        (
            Logic::Sat,
            "echo 'c comment'; echo 's SATISFIABLE'; echo 'v 1 -2'; echo 'v  3\t0'",
            Some(model(&[1, -2, 3])),
        ),
        (Logic::Sat, "echo 'v 1 0'; exit 10", Some(model(&[1]))),
        (
            Logic::Qbf,
            "echo 's cnf 1 10 20'; echo 'V 2 0'; echo 'v 1 0'",
            Some(model(&[1, 2])),
        ),
        // The result counts more than the exit code.
        (
            Logic::Sat,
            "echo 'v 1 0'; echo 's UNSATISFIABLE'; exit 10",
            None,
        ),
    ] {
        assert_eq!(answer(logic, script).unwrap(), expected, "{script}");
    }
}

#[test]
fn formula_files() {
    for (logic, extension) in [(Logic::Sat, "cnf"), (Logic::Qbf, "qdimacs")] {
        let script = Script::new(
            "solver",
            "cp \"$3\" \"$(dirname \"$0\")/formula\"; echo \"$1,$2,${3##*.}\" > \"$(dirname \"$0\")/arguments\"\n\
            exit 20",
        );
        let mut command = script.command();
        command.push("\t-a  \"b c\"");

        let formula = formula(logic);
        let solver = ExternalSolver::from_command(logic, &command, None).unwrap();
        assert_eq!(solver.solve(&formula).unwrap(), None);

        let read = |name| fs::read_to_string(script.directory.path().join(name)).unwrap();
        assert_eq!(read("formula"), formula.to_string());
        assert_eq!(read("arguments"), format!("-a,b c,{extension}\n"));
    }
}

#[test]
fn failures() {
    for (logic, script, message) in [
        (
            Logic::Sat,
            "echo oops",
            "exited with code 0 without reporting a result. The solver printed:\noops\n",
        ),
        (
            Logic::Sat,
            "echo oops >&2; exit 3",
            "exited with code 3 without reporting a result. The solver printed:\noops\n",
        ),
        (
            Logic::Sat,
            "echo; exit 1",
            "exited with code 1 without reporting a result. The solver printed nothing.",
        ),
        (
            Logic::Sat,
            "echo 's UNKNOWN'; exit 20",
            "did not decide the formula. The solver printed:\ns UNKNOWN\n",
        ),
        (
            Logic::Sat,
            "echo 's SATISFIABLE'; exit 10",
            "found the formula satisfiable but did not print a model (\"v\" lines). The solver printed:\n\
            s SATISFIABLE\n",
        ),
        (
            Logic::Qbf,
            "exit 10",
            "found the formula satisfiable but did not print the values of the outermost existential variables (\"V\" \
            lines); QBF solvers usually need an option such as --qdo for that. The solver printed nothing.",
        ),
        (
            Logic::Sat,
            "echo 'v 1 x 0'",
            "printed an unexpected value 'x'. The solver printed:\nv 1 x 0\n",
        ),
        (
            Logic::Sat,
            "echo oops; kill -9 $$",
            "was terminated by signal 9. The solver printed:\noops\n",
        ),
    ] {
        let script = Script::new("solver", script);
        let error = script.solver(logic).solve(&formula(logic)).unwrap_err();
        assert!(!error.is_missing_solver());
        assert_eq!(
            error.to_string(),
            format!("The solver '{}' {message}", script.path.display())
        );
    }

    let missing = formula(Logic::Sat).num_variables() + 1;
    let error = answer(Logic::Sat, &format!("echo 'v 1 {missing} 0'")).unwrap_err();
    let message = format!("printed an unexpected value '{missing}'.");
    assert!(error.to_string().contains(&message), "{error}");
}

#[test]
fn long_outputs() {
    let output_of = |script| {
        let message = answer(Logic::Sat, script).unwrap_err().to_string();
        message.split_once("printed:\n").unwrap().1.to_owned()
    };

    // The end of the output, from the start of a line on.
    let lines = output_of(
        "i=0; while [ $i -lt 1000 ]; do echo \"line $i, long enough\"; i=$((i + 1)); done; printf 'caf\\351\\n'",
    );
    assert!(lines.len() < 5000, "{}", lines.len());

    let lines = lines.lines().collect::<Vec<_>>();
    let ["...", numbered @ .., "caf\u{FFFD}"] = &lines[..] else {
        panic!("{lines:?}");
    };

    let expected = (1000 - numbered.len()..1000).map(|index| format!("line {index}, long enough"));
    assert!(numbered.len() > 1);
    assert!(expected.eq(numbered.iter().copied()));

    // A line that is too long keeps its end.
    let line = output_of("printf 'x%.0s' $(seq 1 20000); echo END");
    assert!(line.len() < 5000, "{}", line.len());
    let end = line.strip_prefix("...\n").unwrap();
    let end = end.strip_suffix("END\n").unwrap();
    assert!(end.len() > 100);
    assert!(end.chars().all(|char| char == 'x'));
}

#[test]
fn too_long_lines() {
    let after_blanks = |len: usize| {
        let blanks = format!("head -c {len} /dev/zero | tr '\\0' ' '");
        answer(
            Logic::Sat,
            &format!("printf 'v 1'; {blanks}; echo 0; exit 10"),
        )
    };

    assert_eq!(after_blanks(1000).unwrap(), Some(model(&[1])));

    let message = after_blanks(1 << 24).unwrap_err().to_string();
    assert!(
        message.contains(" printed a line with more than "),
        "{message}"
    );
}

#[test]
fn time_limits() {
    let script = Script::new("solver", "echo started; exec sleep 60");
    let limit = Duration::from_millis(300);
    let solver = ExternalSolver::from_command(Logic::Sat, script.command(), Some(limit)).unwrap();

    let start = Instant::now();
    let error = solver.solve(&formula(Logic::Sat)).unwrap_err();
    assert!((limit..Duration::from_secs(30)).contains(&start.elapsed()));
    assert!(
        error
            .to_string()
            .ends_with("did not finish within 300ms. The solver printed:\nstarted\n")
    );

    // A solver that is fast enough is not affected.
    let script = Script::new("solver", "sleep 0.05; exit 20");
    let limit = Duration::from_secs(60);
    let solver = ExternalSolver::from_command(Logic::Sat, script.command(), Some(limit)).unwrap();
    let start = Instant::now();
    assert_eq!(solver.solve(&formula(Logic::Sat)).unwrap(), None);
    assert!(start.elapsed() < limit / 2);
}

/// A program that the solver leaves behind keeps the output open.
#[test]
fn remaining_children() {
    let start = Instant::now();
    let result = answer(Logic::Sat, "sleep 60 & echo $! > \"$0.pid\"; exit 20");
    assert_eq!(result.unwrap(), None);
    assert!(start.elapsed() < Duration::from_secs(30));
}

#[test]
fn missing_solvers() {
    for (command, message) in [
        (
            "'/nonexistent/solver -q",
            "The solver command ''/nonexistent/solver -q' has an unterminated quote.",
        ),
        (
            " ",
            "The SAT solver given by the \"solver\" parameter is empty.",
        ),
        (
            "/nonexistent/solver -q",
            "The SAT solver '/nonexistent/solver' given by the \"solver\" parameter cannot be found or is not executable.",
        ),
        (
            "nonexistent-solver",
            "The SAT solver 'nonexistent-solver' given by the \"solver\" parameter cannot be found or is not executable.",
        ),
        // Not a file, and a file that is not executable.
        (
            "/",
            "The SAT solver '/' given by the \"solver\" parameter cannot be found or is not executable.",
        ),
        (
            "/etc/passwd",
            "The SAT solver '/etc/passwd' given by the \"solver\" parameter cannot be found or is not executable.",
        ),
    ] {
        let error = ExternalSolver::from_command(Logic::Sat, command, None).unwrap_err();
        assert!(error.is_missing_solver());
        assert_eq!(error.to_string(), message);
    }

    let script = Script::new("solver", "");
    script.write("#!/nonexistent/shell\n");
    let error = script
        .solver(Logic::Sat)
        .solve(&formula(Logic::Sat))
        .unwrap_err();

    assert!(error.is_missing_solver());
    assert!(error.to_string().starts_with("Cannot run the solver '"));
}

/// The variable with the file for the answers of `solvers_of_the_environment`.
const ANSWERS: &str = "MATA_TEST_ANSWERS";

/// Solves a formula of each logic with the solver of the environment. This is a part of the tests that start it in a
/// process with other variables.
#[test]
#[ignore = "other tests start it"]
fn solvers_of_the_environment() {
    let Some(path) = env::var_os(ANSWERS) else {
        return;
    };

    let answers = [Logic::Sat, Logic::Qbf].map(|logic| {
        ExternalSolver::from_environment(logic, None)
            .and_then(|solver| solver.solve(&formula(logic)))
            .map_or_else(|error| error.to_string(), |model| format!("{model:?}"))
    });

    fs::write(path, answers.join("\n\n")).unwrap();
}

/// The answers of the solvers for SAT and QBF in a process with the given variables. `command` starts the process.
fn answers_with(mut command: Command, variables: &[(&str, &OsStr)]) -> [String; 2] {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("answers");
    let status = command
        .args([
            "--exact",
            "solvers_of_the_environment",
            "--ignored",
            "--quiet",
        ])
        .stdout(Stdio::null())
        .env_remove("MATA_SAT_SOLVER")
        .env_remove("MATA_QBF_SOLVER")
        .env(ANSWERS, &path)
        .envs(variables.iter().copied())
        .status()
        .unwrap();

    assert!(status.success());
    let answers = fs::read_to_string(path).unwrap();
    let (sat, qbf) = answers.split_once("\n\n").unwrap();

    [sat, qbf].map(str::to_owned)
}

fn answers_in(variables: &[(&str, &OsStr)]) -> [String; 2] {
    answers_with(Command::new(env::current_exe().unwrap()), variables)
}

#[test]
fn solvers_in_the_path() {
    let nothing = TempDir::new().unwrap();
    assert_eq!(
        answers_in(&[("PATH", nothing.path().as_os_str())]),
        [
            "No SAT solver found. Install one of cadical, kissat, cryptominisat5, picosat, or give the command running \
            a solver by the environment variable MATA_SAT_SOLVER or by the \"solver\" parameter.",
            "No QBF solver found. Install one of depqbf, caqe, or give the command running a solver by the environment \
            variable MATA_QBF_SOLVER or by the \"solver\" parameter.",
        ]
    );

    // Every solver prints a literal of its own, but only for the arguments that it needs.
    let solver = |name, arguments: &str, literal: i32| {
        let script =
            format!("case \"$*\" in '{arguments}/'*) echo 'v {literal} 0';; esac; exit 10");
        Script::new(name, &script)
    };

    let [cadical, kissat, cryptominisat, picosat, depqbf, caqe] = [
        ("cadical", "-q ", 1),
        ("kissat", "-q ", 2),
        ("cryptominisat5", "--verb 0 ", 3),
        ("picosat", "", 4),
        ("depqbf", "--qdo ", 5),
        ("caqe", "--qdo ", 6),
    ]
    .map(|(name, arguments, literal)| solver(name, arguments, literal));

    let expected = |literal| format!("{:?}", Some(model(&[literal])));

    for (scripts, literals) in [
        ([&picosat, &caqe], [4, 6]),
        ([&cryptominisat, &depqbf], [3, 5]),
        ([&kissat, &caqe], [2, 6]),
        ([&cadical, &depqbf], [1, 5]),
    ] {
        let directories = scripts.map(|script| script.directory.path());
        let path = env::join_paths(directories).unwrap();
        // An empty variable is like none.
        let variables = [("PATH", &*path), ("MATA_SAT_SOLVER", OsStr::new(""))];
        assert_eq!(answers_in(&variables), literals.map(expected));
    }

    // The order of the solvers counts, not the one of the directories.
    let all = [&caqe, &depqbf, &picosat, &cryptominisat, &kissat, &cadical];
    let path = env::join_paths(all.map(|script| script.directory.path())).unwrap();
    assert_eq!(answers_in(&[("PATH", &path)]), [1, 5].map(expected));
}

#[test]
fn solvers_in_variables() {
    let sat = Script::new("solver", "[ \"$1\" = 'a b' ] && echo 'v 1 0'; exit 10");
    let qbf = Script::new("solver", "exit 20");
    let mut command = sat.command();
    command.push(" 'a b'");

    let answers = answers_in(&[
        ("MATA_SAT_SOLVER", &command),
        ("MATA_QBF_SOLVER", &qbf.command()),
    ]);
    assert_eq!(answers, [format!("{:?}", Some(model(&[1]))), "None".into()]);

    let answers = answers_in(&[
        ("MATA_SAT_SOLVER", OsStr::new(" ")),
        ("MATA_QBF_SOLVER", OsStr::new("/nonexistent/solver -q")),
    ]);
    assert_eq!(
        answers,
        [
            "The SAT solver given by the environment variable MATA_SAT_SOLVER is empty.",
            "The QBF solver '/nonexistent/solver' given by the environment variable MATA_QBF_SOLVER cannot be found or \
            is not executable.",
        ]
    );
}

#[test]
fn no_directory_for_temporary_files() {
    let [sat, qbf] = ["solver", "depqbf"].map(|name| Script::new(name, "exit 20"));
    let [sat_answer, qbf_answer] = answers_in(&[
        ("MATA_SAT_SOLVER", &sat.command()),
        ("MATA_QBF_SOLVER", &qbf.command()),
        ("TMPDIR", OsStr::new("/nonexistent")),
    ]);

    assert!(
        sat_answer.starts_with("Cannot write the formula for the solver: "),
        "{sat_answer}"
    );

    // This one is asked for its options before.
    assert!(
        qbf_answer.starts_with("cannot create a file for the output of the solver: "),
        "{qbf_answer}"
    );
}

/// The system forgets how the children of a process end that ignores the signal for this.
#[test]
fn forgotten_children() {
    let [sat, qbf] = ["printf oops", "echo 's cnf 0'"].map(|text| Script::new("solver", text));
    let mut command = Command::new("sh");
    command
        .args(["-c", "trap '' CHLD; exec \"$0\" \"$@\""])
        .arg(env::current_exe().unwrap());

    let answers = answers_with(
        command,
        &[
            ("MATA_SAT_SOLVER", &sat.command()),
            ("MATA_QBF_SOLVER", &qbf.command()),
        ],
    );

    let message = format!(
        "The solver '{}' did not report a result. The solver printed:\noops",
        sat.path.display()
    );
    assert_eq!(answers, [message, "None".into()]);
}

#[test]
fn options_of_depqbf() {
    let count = "echo x >> \"$(dirname \"$0\")/probes\"";
    let help = "echo '  --no-dynamic-nenofex  an option'";
    let result = "[ \"$2\" = --no-dynamic-nenofex ] || exit 3; exit 20";
    let script = Script::new(
        "depqbf",
        &format!("if [ \"$1\" = --help ]; then {count}; {help}; exit 0; fi\n{result}"),
    );
    let mut command = script.command();
    command.push(" --qdo");

    // The program is not asked for its options again for every formula.
    let solver = ExternalSolver::from_command(Logic::Qbf, &command, None).unwrap();

    for _ in 0..3 {
        assert_eq!(solver.solve(&formula(Logic::Qbf)).unwrap(), None);
    }

    let probes = fs::read_to_string(script.directory.path().join("probes")).unwrap();
    assert_eq!(probes, "x\n");

    for (text, arguments) in [
        // The option is there already.
        ("[ $# = 2 ] && exit 20", " --no-dynamic-nenofex"),
        // The program does not know it.
        (
            "if [ $1 = --help ]; then exit 0; fi; [ $# = 2 ] && exit 20",
            " --qdo",
        ),
        // The program does not run without its arguments.
        (
            "if [ $1 = --help ]; then kill -9 $$; fi; [ $# = 2 ] && exit 20",
            " --qdo",
        ),
    ] {
        let script = Script::new("depqbf", text);
        let mut command = script.command();
        command.push(arguments);
        let solver = ExternalSolver::from_command(Logic::Qbf, &command, None).unwrap();
        assert_eq!(solver.solve(&formula(Logic::Qbf)).unwrap(), None, "{text}");
    }
}
