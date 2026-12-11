//! Running the external programs the tool relies on: Cargo, the compiler, git, and the
//! tools of the system.

use std::env;
use std::ffi::{OsStr, OsString};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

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

/// The program the environment variable `variable` names, or `default`, found on the path,
/// when the variable is not set.
fn program_of(variable: &str, default: &str) -> OsString {
    env::var_os(variable).unwrap_or_else(|| OsString::from(default))
}

/// Writes one line on `progress`, the stream on which a command of the tool says what it does.
pub fn say(progress: &mut dyn Write, line: &str) -> Result<()> {
    writeln!(progress, "{line}").map_err(Error::io("write", "the progress stream"))
}

/// A stream of a child process that [`run_stream`] reads as it comes: its standard output, or
/// its error stream.
trait ChildStream: Read + Sized {
    /// What the stream is, in a message: "output", "error stream".
    const NAME: &'static str;

    /// Makes `command` write the stream to a pipe.
    fn pipe(command: &mut Command);

    /// The piped stream of `child`, when it has one.
    fn taken_from(child: &mut Child) -> Option<Self>;
}

impl ChildStream for ChildStdout {
    const NAME: &'static str = "output";

    fn pipe(command: &mut Command) {
        command.stdout(Stdio::piped());
    }

    fn taken_from(child: &mut Child) -> Option<Self> {
        child.stdout.take()
    }
}

impl ChildStream for ChildStderr {
    const NAME: &'static str = "error stream";

    fn pipe(command: &mut Command) {
        command.stderr(Stdio::piped());
    }

    fn taken_from(child: &mut Child) -> Option<Self> {
        child.stderr.take()
    }
}

/// Runs `command` to its end, its standard input closed and its standard output given to `read`
/// as it comes, to its very end: what `read` gave, and the status the command ended with
/// ([`run_stream`]).
pub fn run_reading<T>(
    command: &mut Command,
    read: impl FnOnce(BufReader<ChildStdout>) -> Result<T>,
) -> Result<(T, ExitStatus)> {
    run_stream(command, |stream: ChildStdout, _| {
        read(BufReader::new(stream))
    })
}

/// How the error stream of a command is read once the command may have ended
/// ([`run_reading_errors`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndOfReading {
    /// How often the command is looked at while its stream says nothing: a short step, never
    /// nothing, which bounds how late its end is seen.
    pub look_every: Duration,
    /// How long the stream is still read once the command was seen ended; nothing: what the
    /// thread passed on already is given, then the reading ends.
    pub after_end: Duration,
}

/// Runs `command` to its end, its standard input closed and its error stream given to `read` as
/// it comes: what `read` gave, and the status the command ended with ([`run_stream`]). The end of
/// the command decides: a thread reads the pipe; the command is looked at every
/// `end.look_every` while the stream says nothing; once it was seen ended, the stream is still
/// read for `end.after_end`, then what the thread passed on already is given, and the reading
/// ends. A program the command left running, which holds the stream, never holds the caller;
/// the thread still held by such a program is left to it. A thread the system does not give
/// fails the call.
pub fn run_reading_errors<T>(
    command: &mut Command,
    end: EndOfReading,
    read: impl FnOnce(StreamReader<'_>) -> Result<T>,
) -> Result<(T, ExitStatus)> {
    run_stream(command, |stream: ChildStderr, child| {
        let (sender, pieces) = mpsc::channel();
        std::thread::Builder::new()
            .spawn(move || pass_pieces(stream, &sender))
            .map_err(|error| Error::Failed {
                message: format!("the system gives no thread to read the error stream: {error}"),
            })?;
        read(StreamReader {
            pieces,
            piece: Vec::new(),
            given: 0,
            child,
            end,
            ended_at: None,
            closed_at: None,
        })
    })
}

/// A stream of a child process read by a thread of its own, which passes what it reads on, so
/// that the end of the child, not only the end of the stream, ends the reading
/// ([`run_reading_errors`]).
pub struct StreamReader<'c> {
    /// What the thread read, piece by piece, each with the instant it was read; disconnected at
    /// the end of the stream.
    pieces: Receiver<(Instant, Vec<u8>)>,
    /// The piece being read, and how much of it was given already.
    piece: Vec<u8>,
    given: usize,
    /// The child: looked at, never waited for here.
    child: &'c mut Child,
    /// How the child is looked at, and how long the stream is read once it ended.
    end: EndOfReading,
    /// When the child was seen ended.
    ended_at: Option<Instant>,
    /// When the reading closed, `after_end` after the end: what the thread read until then is
    /// still given, nothing read after.
    closed_at: Option<Instant>,
}

impl StreamReader<'_> {
    /// The next piece, or `None` at the end of the stream, or once the child was seen ended
    /// `after_end` ago and every piece the thread passed on was given.
    fn next_piece(&mut self) -> io::Result<Option<Vec<u8>>> {
        if let Some(closed) = self.closed_at {
            // What the thread read before the close, and nothing after: a program that still
            // writes never holds the reading.
            return Ok(self
                .pieces
                .try_recv()
                .ok()
                .filter(|(read_at, _)| *read_at <= closed)
                .map(|(_, piece)| piece));
        }
        loop {
            if self.ended_at.is_none() && self.child.try_wait()?.is_some() {
                self.ended_at = Some(Instant::now());
            }
            let wait = match self.ended_at {
                Some(at) => match self.end.after_end.checked_sub(at.elapsed()) {
                    Some(left) if !left.is_zero() => left,
                    // Ended long enough: what still holds the stream is not the child. What
                    // the thread read already is given first, then the reading ends.
                    _ => {
                        self.closed_at = Some(Instant::now());
                        return self.next_piece();
                    }
                },
                // Not seen ended yet: looked at again after a short step, while the stream says
                // nothing.
                None => self.end.look_every,
            };
            match self.pieces.recv_timeout(wait) {
                Ok((_, piece)) => return Ok(Some(piece)),
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

impl Read for StreamReader<'_> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let count = {
            let left = self.fill_buf()?;
            let count = left.len().min(into.len());
            into[..count].copy_from_slice(&left[..count]);
            count
        };
        self.consume(count);
        Ok(count)
    }
}

impl BufRead for StreamReader<'_> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        while self.given == self.piece.len() {
            match self.next_piece()? {
                Some(piece) => {
                    self.piece = piece;
                    self.given = 0;
                }
                None => return Ok(&[]),
            }
        }
        Ok(&self.piece[self.given..])
    }

    fn consume(&mut self, amount: usize) {
        self.given = (self.given + amount).min(self.piece.len());
    }
}

/// Runs `command` to its end, its standard input closed and its stream `S` given to `read` as it
/// comes, with the child: what `read` gave, and the status the command ended with. When the
/// stream cannot be read, the command is stopped and waited for before the error: it never runs
/// on behind the tool, holding the lock of a build directory or of the machine.
fn run_stream<S: ChildStream, T>(
    command: &mut Command,
    read: impl FnOnce(S, &mut Child) -> Result<T>,
) -> Result<(T, ExitStatus)> {
    S::pipe(command);
    let mut child = command
        .stdin(Stdio::null())
        .spawn()
        .map_err(spawn_error(command))?;
    let read = match S::taken_from(&mut child) {
        Some(stream) => read(stream, &mut child),
        None => Err(Error::Failed {
            message: format!("{} gave no {} to read", describe(command), S::NAME),
        }),
    };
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

/// Reads `stream` to its end, each piece the system gives passed to `sender`; stops early when
/// no one reads any more. A read the system interrupts is read again; any other error of the
/// stream ends it as its end would.
fn pass_pieces(stream: impl Read, sender: &Sender<(Instant, Vec<u8>)>) {
    let mut stream = BufReader::new(stream);
    loop {
        let piece = match stream.fill_buf() {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Ok([]) | Err(_) => return,
            Ok(piece) => piece.to_vec(),
        };
        stream.consume(piece.len());
        if sender.send((Instant::now(), piece)).is_err() {
            return;
        }
    }
}

/// What the commands that run on the machine of a bench read of it: whether a variable is set
/// in the environment, the Cargo that builds, the lock of the machine. Those of the process, but
/// for a test, which replaces them so that neither the environment nor the lock of its machine
/// is read.
#[derive(Clone, Debug)]
pub struct Surroundings {
    /// Whether a variable is set in the environment.
    pub is_set: bench_runner::VariableTest,
    /// The Cargo that builds and runs a bench.
    pub cargo: OsString,
    /// The lock of the machine (`bench_runner::machine_lock()`).
    pub machine_lock: PathBuf,
}

impl Surroundings {
    /// Those of the process.
    pub fn of_the_process() -> Self {
        Self {
            is_set: crate::settings::set_in_environment,
            cargo: cargo_program(),
            machine_lock: bench_runner::machine_lock(),
        }
    }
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

/// A git command that acts on the repository of `root`, and on no other, with no optional
/// lock: the one git command of the benches and the tool.
pub use bench_runner::git_command as git;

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
}
