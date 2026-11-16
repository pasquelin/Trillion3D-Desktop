//! Running the external programs the tool relies on: Cargo, the compiler, git.

use std::env;
use std::ffi::OsStr;
use std::process::{Command, Stdio};

use crate::error::{Error, Result};

/// Environment variable through which Cargo tells a program it runs which Cargo to call.
const CARGO_VARIABLE: &str = "CARGO";

/// Name under which Cargo is looked up when no Cargo started the tool.
pub const CARGO_PROGRAM: &str = "cargo";

/// A command that runs the Cargo which started the tool, or the one found on the path.
pub fn cargo() -> Command {
    match env::var_os(CARGO_VARIABLE) {
        Some(program) => Command::new(program),
        None => Command::new(CARGO_PROGRAM),
    }
}

/// Runs a command to its end and returns what it printed on its standard output.
///
/// The command reads nothing: the tool never waits for an answer. Its error stream is
/// captured, and comes back in the error when the command fails.
pub fn capture(command: &mut Command) -> Result<String> {
    let output = command
        .stdin(Stdio::null())
        .output()
        .map_err(|source| Error::Spawn {
            program: program_of(command),
            source,
        })?;
    if !output.status.success() {
        return Err(Error::CommandFailed {
            command: describe(command),
            code: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    String::from_utf8(output.stdout).map_err(|_| Error::NotUtf8 {
        origin: format!("the output of `{}`", describe(command)),
    })
}

/// The first line a command prints, for a fact that is recorded when it can be read and
/// left unknown otherwise: `None` when the command is absent, fails or prints nothing.
pub fn first_line(command: &mut Command) -> Option<String> {
    // No error is built here, unlike `capture`: a failure only makes the fact unknown, so
    // the error stream is not even read.
    let output = command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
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

/// The program a command runs, for a message.
pub fn program_of(command: &Command) -> String {
    command.get_program().to_string_lossy().into_owned()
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

/// Punctuation a POSIX shell takes literally outside quotes, besides ASCII letters and
/// digits.
const SHELL_PLAIN_PUNCTUATION: &str = "_-./=:,@+";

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
    }

    #[test]
    fn reports_a_command_that_fails() {
        let mut command = cargo();
        command.arg("xtask-test-no-such-subcommand");
        match capture(&mut command) {
            Err(Error::CommandFailed { code, stderr, .. }) => {
                assert_ne!(code, Some(0));
                assert!(!stderr.is_empty());
            }
            other => panic!("expected a failed command, got {other:?}"),
        }
    }
}
