//! Running the external programs the tool relies on: Cargo, the compiler, git, and the
//! tools of the system.

use std::env;
use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};

use crate::error::{Error, FailureOutput, Result};

/// Environment variable through which Cargo tells a program it runs which Cargo to call.
const CARGO_VARIABLE: &str = "CARGO";

/// Name under which Cargo is looked up when no Cargo started the tool.
pub const CARGO_PROGRAM: &str = "cargo";

/// Environment variable that names the compiler Cargo runs, when it is not the one on the
/// path.
const COMPILER_VARIABLE: &str = "RUSTC";

/// Name under which the compiler is looked up otherwise.
const COMPILER_PROGRAM: &str = "rustc";

/// Name under which git is looked up.
const GIT_PROGRAM: &str = "git";

/// Variables through which a caller of the tool, such as a git hook, can point git at
/// another repository than the one of the directory it is given, or change how git reads
/// it. They are removed from every git command the tool runs. The list is the one
/// `git rev-parse --local-env-vars` prints (git 2.54): the variables local to a
/// repository, which git itself clears when it moves to another one.
const GIT_REDIRECTING_VARIABLES: [&str; 15] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_OBJECT_DIRECTORY",
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_GRAFT_FILE",
    "GIT_INDEX_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_REPLACE_REF_BASE",
    "GIT_PREFIX",
    "GIT_SHALLOW_FILE",
    "GIT_COMMON_DIR",
];

/// Punctuation a POSIX shell takes literally outside quotes, besides ASCII letters and
/// digits.
const SHELL_PLAIN_PUNCTUATION: &str = "_-./=:,@+";

/// A command that runs the program named by the environment variable `variable`, or the
/// program `default` found on the path when the variable is not set.
fn program(variable: &str, default: &str) -> Command {
    match env::var_os(variable) {
        Some(program) => Command::new(program),
        None => Command::new(default),
    }
}

/// A command that runs the Cargo which started the tool, or the one found on the path.
pub fn cargo() -> Command {
    program(CARGO_VARIABLE, CARGO_PROGRAM)
}

/// A command that runs the compiler Cargo would run.
pub fn compiler() -> Command {
    program(COMPILER_VARIABLE, COMPILER_PROGRAM)
}

/// A git command that acts on the repository of `root`, and on no other: what the
/// environment of the caller says about another repository is removed.
pub fn git(root: &Path) -> Command {
    let mut command = Command::new(GIT_PROGRAM);
    for variable in GIT_REDIRECTING_VARIABLES {
        command.env_remove(variable);
    }
    command.arg("-C").arg(root);
    command
}

/// Runs a command to its end and returns what it printed on its standard output.
///
/// The command reads nothing: the tool never waits for an answer. Its error stream is
/// captured, and comes back in the error when the command fails.
pub fn capture(command: &mut Command) -> Result<String> {
    let output = command
        .stdin(Stdio::null())
        .output()
        .map_err(spawn_error(command))?;
    if !output.status.success() {
        return Err(failure(
            command,
            output.status,
            FailureOutput::Captured(String::from_utf8_lossy(&output.stderr).into_owned()),
        ));
    }
    String::from_utf8(output.stdout).map_err(|_| Error::NotUtf8 {
        origin: format!("the output of `{}`", describe(command)),
    })
}

/// What a command printed on its standard output, whether it succeeded or not, for facts
/// that are read when they can be: `None` when the command cannot be started or prints
/// text that is not UTF-8. A program that reports several facts and fails on one of them
/// still gives the others; a program whose status is part of its answer, such as
/// `git check-ignore`, still gives what it printed.
pub fn lenient_output(command: &mut Command) -> Option<String> {
    String::from_utf8(quiet_output(command)?.stdout).ok()
}

/// The first line a command prints, for a fact that is recorded when it can be read and
/// left unknown otherwise: `None` when the command is absent, fails or prints nothing.
// Only the description of the machine reads facts this way, and only on the system
// it describes.
#[cfg(any(target_os = "macos", test))]
pub fn first_line(command: &mut Command) -> Option<String> {
    let output = quiet_output(command)?;
    if !output.status.success() {
        return None;
    }
    let line = std::str::from_utf8(&output.stdout)
        .ok()?
        .lines()
        .next()?
        .trim();
    (!line.is_empty()).then(|| line.to_owned())
}

/// Runs a command that reads a fact, to its end: `None` when it cannot be started.
///
/// No error is built here, unlike `capture`: a failure only makes the fact unknown, so
/// the error stream is not even read.
fn quiet_output(command: &mut Command) -> Option<std::process::Output> {
    command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
}

/// The error for a command that could not be started. The name of the program is only
/// written out when the error happens.
pub fn spawn_error(command: &Command) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Spawn {
        program: command.get_program().to_string_lossy().into_owned(),
        source,
    }
}

/// The error for a command that ran and ended with `status`, a failure, leaving `output`
/// to explain it.
pub fn failure(command: &Command, status: ExitStatus, output: FailureOutput) -> Error {
    Error::CommandFailed {
        command: describe(command),
        code: status.code(),
        output,
    }
}

/// A command line as one would type it in a shell.
pub fn describe(command: &Command) -> String {
    command_line(command.get_program(), command.get_args())
}

/// A program and its arguments as one would type them in a shell.
pub fn command_line<'a>(program: &OsStr, arguments: impl IntoIterator<Item = &'a OsStr>) -> String {
    let mut line = String::new();
    quote_into(&program.to_string_lossy(), &mut line);
    for argument in arguments {
        line.push(' ');
        quote_into(&argument.to_string_lossy(), &mut line);
    }
    line
}

/// Quotes one argument for a POSIX shell, when it needs it. The tool itself quotes whole
/// command lines; the tests check single words.
#[cfg(test)]
pub fn quote(argument: &str) -> String {
    let mut quoted = String::new();
    quote_into(argument, &mut quoted);
    quoted
}

/// Appends one argument to `line`, quoted for a POSIX shell when it needs it.
fn quote_into(argument: &str, line: &mut String) {
    let plain = !argument.is_empty()
        && argument.chars().all(|character| {
            character.is_ascii_alphanumeric() || SHELL_PLAIN_PUNCTUATION.contains(character)
        });
    if plain {
        line.push_str(argument);
        return;
    }
    line.push('\'');
    for (index, piece) in argument.split('\'').enumerate() {
        if index > 0 {
            // A quote closes the quoted text, is written escaped, and reopens it.
            line.push_str("'\\''");
        }
        line.push_str(piece);
    }
    line.push('\'');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_only_what_a_shell_would_split() {
        assert_eq!(quote("--profile=dev"), "--profile=dev");
        assert_eq!(quote("target/xtask/build-time"), "target/xtask/build-time");
        assert_eq!(quote(""), "''");
        assert_eq!(quote("two words"), "'two words'");
        assert_eq!(quote("it's"), "'it'\\''s'");
        assert_eq!(quote("a\"b"), "'a\"b'");
        // Letters beyond ASCII are quoted: a shell's reading of them depends on its locale.
        assert_eq!(quote("mesures/été"), "'mesures/été'");
    }

    #[test]
    fn describes_a_command_line() {
        let mut command = Command::new("cargo");
        command.args(["build", "--config", "build.jobs = 2"]);
        assert_eq!(describe(&command), "cargo build --config 'build.jobs = 2'");
    }

    #[test]
    fn reports_a_program_that_does_not_exist() {
        let mut command = Command::new("xtask-test-no-such-program");
        assert!(matches!(capture(&mut command), Err(Error::Spawn { .. })));
        assert_eq!(first_line(&mut command), None);
        assert_eq!(lenient_output(&mut command), None);
    }

    #[test]
    fn reports_a_command_that_fails() {
        let mut command = cargo();
        command.arg("xtask-test-no-such-subcommand");
        match capture(&mut command) {
            Err(Error::CommandFailed {
                code,
                output: FailureOutput::Captured(stderr),
                ..
            }) => {
                assert_ne!(code, Some(0));
                assert!(!stderr.is_empty());
            }
            other => panic!("expected a failed command, got {other:?}"),
        }
        // A fact read from a command that fails is unknown.
        assert_eq!(first_line(&mut command), None);
    }

    #[test]
    fn reads_the_first_line_of_a_command_that_succeeds() {
        let mut command = cargo();
        command.arg("--version");
        let line = first_line(&mut command);
        assert!(
            line.as_deref()
                .is_some_and(|line| line.starts_with("cargo ")),
            "{line:?}"
        );
    }

    #[test]
    fn acts_on_the_repository_it_is_given() {
        let command = git(Path::new("/w"));
        let removed: Vec<&OsStr> = command
            .get_envs()
            .filter(|(_, value)| value.is_none())
            .map(|(name, _)| name)
            .collect();
        assert_eq!(removed.len(), GIT_REDIRECTING_VARIABLES.len());
        for variable in GIT_REDIRECTING_VARIABLES {
            assert!(removed.contains(&OsStr::new(variable)), "{variable}");
        }
    }
}
