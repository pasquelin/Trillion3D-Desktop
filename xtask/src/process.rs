//! Running the external programs the tool relies on: Cargo, the compiler, git, and the
//! tools of the system.

use std::env;
use std::ffi::{OsStr, OsString};
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdout, Command, ExitStatus, Stdio};

use bench_runner::GIT_REDIRECTING_VARIABLES;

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

/// The program the environment variable `variable` names, or `default`, found on the path,
/// when the variable is not set.
fn program_of(variable: &str, default: &str) -> OsString {
    env::var_os(variable).unwrap_or_else(|| OsString::from(default))
}

/// Writes one line on `progress`, the stream on which a command of the tool says what it does.
pub fn say(progress: &mut dyn Write, line: &str) -> Result<()> {
    writeln!(progress, "{line}").map_err(Error::io("write", "the progress stream"))
}

/// Runs `command` to its end, its standard input closed and its standard output given to `read`
/// as it comes: what `read` gave, and the status the command ended with. When the output cannot
/// be read, the command is stopped and waited for before the error: it never runs on behind the
/// tool, holding the lock of a build directory.
pub fn run_reading<T>(
    command: &mut Command,
    read: impl FnOnce(BufReader<ChildStdout>) -> Result<T>,
) -> Result<(T, ExitStatus)> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(spawn_error(command))?;
    let read = child
        .stdout
        .take()
        .ok_or_else(|| Error::Failed {
            message: format!("{} gave no output to read", describe(command)),
        })
        .and_then(|output| read(BufReader::new(output)));
    let read = match read {
        Ok(read) => read,
        Err(error) => {
            // Stopped or already ended, the command is waited for; the error read is the one said.
            let _stopped = child.kill().is_ok();
            let _waited = child.wait().is_ok();
            return Err(error);
        }
    };
    let status = child
        .wait()
        .map_err(Error::io("wait for", describe(command)))?;
    Ok((read, status))
}

/// The Cargo which started the tool, or the one found on the path.
pub fn cargo_program() -> OsString {
    program_of(CARGO_VARIABLE, CARGO_PROGRAM)
}

/// A command that runs the Cargo which started the tool, or the one found on the path.
pub fn cargo() -> Command {
    Command::new(cargo_program())
}

/// A command that runs the compiler Cargo would run.
pub fn compiler() -> Command {
    Command::new(program_of(COMPILER_VARIABLE, COMPILER_PROGRAM))
}

/// A git command that acts on the repository of `root`, and on no other: what the
/// environment of the caller says about another repository is removed (the variables of
/// `bench_runner::GIT_REDIRECTING_VARIABLES`, shared with the benches), and it takes no
/// optional lock (a `git status` never takes `index.lock` from another session's `git add`).
pub fn git(root: &Path) -> Command {
    let mut command = Command::new(GIT_PROGRAM);
    for variable in GIT_REDIRECTING_VARIABLES {
        command.env_remove(variable);
    }
    command.arg("--no-optional-locks").arg("-C").arg(root);
    command
}

/// The root of the repository that holds `start`.
pub fn repository_root(start: &Path) -> Result<PathBuf> {
    let top = capture(git(start).args(["rev-parse", "--show-toplevel"]))?;
    Ok(PathBuf::from(top.trim()))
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

/// A program and its arguments as one would type them in a shell, each word quoted when it
/// needs it (`bench_runner::quote`, the one quoting of the repository).
pub fn command_line<'a>(program: &OsStr, arguments: impl IntoIterator<Item = &'a OsStr>) -> String {
    let mut line = bench_runner::quote(&program.to_string_lossy());
    for argument in arguments {
        line.push(' ');
        line.push_str(&bench_runner::quote(&argument.to_string_lossy()));
    }
    line
}

/// The command line `cargo` and `words`, as a result writes it to be run again: each word as
/// `bench_runner::shell_word` writes it, quoted when it needs it and the system's temporary
/// folder through its variable, so that hiding the personal paths of the line, as a series
/// does, leaves no mask a shell would read as a redirection.
pub fn replay_line(words: &[String]) -> String {
    let mut line = String::from(CARGO_PROGRAM);
    for word in words {
        line.push(' ');
        line.push_str(&bench_runner::shell_word(word));
    }
    line
}

/// Splits a line the way a POSIX shell does, for the words [`command_line`] writes, and
/// those Cargo writes for the commands it runs: plain words, a character after `\`, and
/// single-quoted text with `'\''` for a quote. A redirection a shell would read outside
/// quotes, `<` or `>`, ends the word and stands as a word of its own.
pub fn shell_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = None::<String>;
    let mut quoted = false;
    let mut characters = line.chars();
    while let Some(character) = characters.next() {
        match (character, quoted) {
            ('\'', _) => {
                quoted = !quoted;
                word.get_or_insert_with(String::new);
            }
            ('\\', false) => word
                .get_or_insert_with(String::new)
                .extend(characters.next()),
            (' ', false) => words.extend(word.take()),
            ('<' | '>', false) => {
                words.extend(word.take());
                words.push(character.to_string());
            }
            (character, _) => word.get_or_insert_with(String::new).push(character),
        }
    }
    words.extend(word);
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a command writes is given to the reading as it comes, and the status of its end
    /// comes back with what the reading gave; a reading that fails is the error said.
    #[cfg(unix)]
    #[test]
    fn a_command_is_read_to_its_end() -> Result<()> {
        use std::io::BufRead as _;

        let mut writes = Command::new("printf");
        writes.arg("one\\ntwo\\n");
        let (lines, status) = run_reading(&mut writes, |output| Ok(output.lines().count()))?;
        assert_eq!(lines, 2);
        assert!(status.success());
        let mut fails = Command::new("false");
        let ((), status) = run_reading(&mut fails, |_| Ok(()))?;
        assert!(!status.success());
        let refused = run_reading(&mut Command::new("true"), |_| -> Result<()> {
            Err(Error::Failed {
                message: "unread".to_owned(),
            })
        });
        assert!(matches!(refused, Err(Error::Failed { message }) if message == "unread"));
        Ok(())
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
        // No optional lock: a `git status` of the tool never takes `index.lock` from another
        // session's `git add`; and the folder stays in the command, as `-C`.
        let arguments: Vec<&OsStr> = command.get_args().collect();
        assert_eq!(
            arguments,
            [
                OsStr::new("--no-optional-locks"),
                OsStr::new("-C"),
                OsStr::new("/w")
            ]
        );
    }

    /// The conformity check depends on no crate of the repository and keeps its own list of
    /// the variables that redirect git: it is the benches' list, in any order.
    #[test]
    fn the_conformity_check_removes_the_same_git_variables_as_the_benches() {
        use std::collections::BTreeSet;
        let benches: BTreeSet<&str> = GIT_REDIRECTING_VARIABLES.iter().copied().collect();
        let check: BTreeSet<&str> = conformity_check::GIT_REDIRECTING_VARIABLES
            .iter()
            .copied()
            .collect();
        assert_eq!(
            benches, check,
            "the benches' list, then the conformity check's"
        );
    }
}
