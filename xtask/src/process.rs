//! Running the external programs the tool relies on: Cargo, the compiler, git, and the
//! tools of the system.

use std::env;
use std::ffi::{OsStr, OsString};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, BufRead, BufReader, PipeWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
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

/// Runs `command` to its end, its standard input closed and its standard output given to `read`
/// as it comes, to its very end: what `read` gave, and the status the command ended with
/// ([`run_with`]).
pub fn run_reading<T>(
    command: &mut Command,
    read: impl FnOnce(BufReader<ChildStdout>) -> Result<T>,
) -> Result<(T, ExitStatus)> {
    command.stdout(Stdio::piped());
    run_with(command, |command, child| match child.stdout.take() {
        Some(stream) => read(BufReader::new(stream)),
        None => Err(Error::Failed {
            message: format!("{} gave no output to read", describe(command)),
        }),
    })
}

/// How the error stream of a command is read once the command may have ended
/// ([`run_reading_errors`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndOfReading {
    /// How often the command is looked at while its stream says nothing: a short step, never
    /// nothing, which bounds how late its end is seen.
    pub look_every: Duration,
    /// How long the stream is still read once everything the command wrote before its end was
    /// read: what a program it left running writes then, until that program lets the stream
    /// go. Nothing: the reading ends as soon as what the command wrote is read.
    pub after_end: Duration,
}

/// Fixed (format): what opens the mark the tool writes on the error stream of a command once it
/// saw it ended: a byte no text writes, then the name of the mark; a number drawn for each run
/// follows, so that no program writes the same.
const END_MARK_HEAD: &[u8] = b"\0t3dd-seen-ended-";

/// Fixed (format): what closes the mark of the end of a command, after its number.
const END_MARK_TAIL: &[u8] = b"\0";

/// A mark of the end of a command no program writes: its head, a number of 128 bits drawn for
/// this run by the hashing of the standard library, whose keys are random, and its tail. Far
/// shorter than the least write a pipe keeps whole (`PIPE_BUF`, 512 bytes at least).
fn end_mark() -> Vec<u8> {
    let draw = || RandomState::new().hash_one(std::process::id());
    let mut mark = END_MARK_HEAD.to_vec();
    mark.extend_from_slice(format!("{:016x}{:016x}", draw(), draw()).as_bytes());
    mark.extend_from_slice(END_MARK_TAIL);
    mark
}

/// Runs `command` to its end, its standard input closed and its error stream given to `read` as
/// it comes: what `read` gave, and the status the command ended with ([`run_with`]). The end of
/// the command decides: a thread reads the pipe; the command is looked at every
/// `end.look_every` while the stream says nothing. Once it is seen ended, the tool writes a mark
/// on the stream, through a copy of its writing end it kept, and the stream is read up to that
/// mark: everything the command wrote before its end comes before it in the pipe, and is given,
/// however late the thread reads, whatever `end.after_end`. Past the mark, the stream is still
/// read until its end, at most `end.after_end`: a program the command left running, which holds
/// the stream, never holds the caller longer; the thread still held by such a program is left to
/// it. A thread the system does not give, or a pipe it does not give, fails the call.
///
/// The way of the standard library (`Child::wait_with_output`) reads a stream to its end, which
/// a program left running holding it delays without bound; a bound alone, from the end of the
/// command, loses what the thread had not read yet on a loaded machine. The mark makes the end of
/// what the command wrote a fact read in the stream, not a duration.
pub fn run_reading_errors<T>(
    command: &mut Command,
    end: EndOfReading,
    read: impl FnOnce(StreamReader<'_>) -> Result<T>,
) -> Result<(T, ExitStatus)> {
    run_reading_errors_through(command, end, |stream, _| stream, read)
}

/// [`run_reading_errors`], the thread reading what `wrap` makes of the reading end of the pipe
/// once the child started: the reading end itself, but for a test that holds it back.
fn run_reading_errors_through<S: Read + Send + 'static, T>(
    command: &mut Command,
    end: EndOfReading,
    wrap: impl FnOnce(io::PipeReader, &Child) -> S,
    read: impl FnOnce(StreamReader<'_>) -> Result<T>,
) -> Result<(T, ExitStatus)> {
    let (stream, writer) = io::pipe().map_err(Error::io("open", "a pipe for the error stream"))?;
    let kept = writer
        .try_clone()
        .map_err(Error::io("copy", "the writing end of the error stream"))?;
    command.stderr(writer);
    run_with(command, |command, child| {
        // The command holds its copy of the writing end until it is given another stream: the
        // stream would never end while it holds it.
        command.stderr(Stdio::null());
        let stream = wrap(stream, child);
        read(StreamReader::reading(stream, kept, child, end)?)
    })
}

/// Runs `command` to its end, its standard input closed, its streams as the caller set them,
/// with `read` given the command and the child once it started: what `read` gave, and the status
/// the command ended with. When `read` fails, the command is stopped and waited for before the
/// error: it never runs on behind the tool, holding the lock of a build directory or of the
/// machine.
fn run_with<T>(
    command: &mut Command,
    read: impl FnOnce(&mut Command, &mut Child) -> Result<T>,
) -> Result<(T, ExitStatus)> {
    let mut child = command
        .stdin(Stdio::null())
        .spawn()
        .map_err(spawn_error(command))?;
    let read = match read(command, &mut child) {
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

/// What the thread that reads a stream passes on, each with the instant it was read: a piece
/// read; or that it read the mark of the end, once.
enum Passed {
    Piece(Vec<u8>),
    Mark,
}

/// Where the reading of a stream is.
#[derive(Clone, Copy)]
enum Reading {
    /// The command was not seen ended yet.
    Running,
    /// The command was seen ended and its mark written: the stream is read up to it.
    ToTheMark,
    /// The mark was read at that instant: what a program left running writes is still read,
    /// at most `after_end` from it.
    PastTheMark(Instant),
    /// The reading closed at that instant: what the thread read until then is still given,
    /// nothing read after.
    Closed(Instant),
}

/// A stream of a child process read by a thread of its own, which passes what it reads on, so
/// that the end of the child, not only the end of the stream, ends the reading
/// ([`run_reading_errors`]).
pub struct StreamReader<'c> {
    /// What the thread passed on; disconnected at the end of the stream.
    pieces: Receiver<(Instant, Passed)>,
    /// The piece being read, and how much of it was given already.
    piece: Vec<u8>,
    given: usize,
    /// The child: looked at, never waited for here.
    child: &'c mut Child,
    /// How the child is looked at, and how long the stream is read past the mark.
    end: EndOfReading,
    /// The copy of the writing end of the stream the tool kept, and the mark it writes there
    /// once it sees the child ended; given up then.
    marker: Option<(PipeWriter, Vec<u8>)>,
    /// Where the reading is.
    reading: Reading,
}

impl<'c> StreamReader<'c> {
    /// The reading of `stream`, the error stream of `child`, by a thread of its own, the tool
    /// holding `kept`, a copy of its writing end. A thread the system does not give fails it.
    fn reading(
        stream: impl Read + Send + 'static,
        kept: PipeWriter,
        child: &'c mut Child,
        end: EndOfReading,
    ) -> Result<Self> {
        let mark = end_mark();
        let (sender, pieces) = mpsc::channel();
        let searched = mark.clone();
        std::thread::Builder::new()
            .spawn(move || pass_pieces(stream, &searched, &sender))
            .map_err(|error| Error::Failed {
                message: format!("the system gives no thread to read the error stream: {error}"),
            })?;
        Ok(Self {
            pieces,
            piece: Vec::new(),
            given: 0,
            child,
            end,
            marker: Some((kept, mark)),
            reading: Reading::Running,
        })
    }

    /// Writes the mark of the end on the stream and gives up the writing end the tool kept: the
    /// stream is then read up to the mark. A mark that cannot be written (the thread no longer
    /// reads) leaves the reading past it at once, bounded by `after_end`.
    fn mark_the_end(&mut self) {
        let written = self
            .marker
            .take()
            .is_some_and(|(mut kept, mark)| kept.write_all(&mark).is_ok());
        self.reading = if written {
            Reading::ToTheMark
        } else {
            Reading::PastTheMark(Instant::now())
        };
    }

    /// The next piece, or `None` at the end of the stream, or once the mark was read
    /// `after_end` ago and every piece the thread passed on was given.
    fn next_piece(&mut self) -> io::Result<Option<Vec<u8>>> {
        loop {
            // How long the thread is waited for; `None`: whatever it takes.
            let wait = match self.reading {
                Reading::Closed(closed) => {
                    // What the thread read before the close, and nothing after: a program that
                    // still writes never holds the reading.
                    return Ok(match self.pieces.try_recv() {
                        Ok((read_at, Passed::Piece(piece))) if read_at <= closed => Some(piece),
                        _ => None,
                    });
                }
                Reading::Running => {
                    if self.child.try_wait()?.is_some() {
                        self.mark_the_end();
                        continue;
                    }
                    // Not seen ended yet: looked at again after a short step, while the stream
                    // says nothing.
                    Some(self.end.look_every)
                }
                // Everything the command wrote comes before the mark: waited for whatever it
                // takes the thread to read, which ends when the stream does.
                Reading::ToTheMark => None,
                Reading::PastTheMark(at) => match self.end.after_end.checked_sub(at.elapsed()) {
                    Some(left) if !left.is_zero() => Some(left),
                    // Past the mark long enough: what still holds the stream is not the command.
                    // What the thread read already is given first, then the reading ends.
                    _ => {
                        self.reading = Reading::Closed(Instant::now());
                        continue;
                    }
                },
            };
            let passed = match wait {
                Some(wait) => match self.pieces.recv_timeout(wait) {
                    Err(RecvTimeoutError::Timeout) => continue,
                    received => received.ok(),
                },
                None => self.pieces.recv().ok(),
            };
            match passed {
                Some((_, Passed::Piece(piece))) => return Ok(Some(piece)),
                Some((_, Passed::Mark)) => self.reading = Reading::PastTheMark(Instant::now()),
                None => return Ok(None),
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

/// Reads `stream` to its end, each piece the system gives passed to `sender`, and `mark`, the
/// first time it comes, passed as the mark, never as text; stops early when no one reads any
/// more. A read the system interrupts is read again; any other error of the stream ends it as
/// its end would.
///
/// Until the mark, the end of what was read that could start it is held back for the next
/// piece; with a mark that opens with a byte no text writes, that is nothing, almost always.
/// Each byte is copied once, and searched for the first byte of the mark alone but where it is.
fn pass_pieces(stream: impl Read, mark: &[u8], sender: &Sender<(Instant, Passed)>) {
    let mut stream = BufReader::new(stream);
    // A start of the mark the last piece ended on, while the mark is still awaited.
    let mut held: Vec<u8> = Vec::new();
    let mut marked = false;
    let pass = |passed: Passed| sender.send((Instant::now(), passed)).is_ok();
    loop {
        let read = match stream.fill_buf() {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Ok([]) | Err(_) => {
                // A start of the mark the stream ended on was text.
                if !held.is_empty() {
                    let _passed = pass(Passed::Piece(held));
                }
                return;
            }
            Ok(read) => read,
        };
        let length = read.len();
        let (text, after_mark) = if marked {
            (read.to_vec(), None)
        } else {
            // What is searched: what was held, then what was read.
            let joined: Vec<u8>;
            let searched: &[u8] = if held.is_empty() {
                read
            } else {
                held.extend_from_slice(read);
                joined = std::mem::take(&mut held);
                &joined
            };
            match find_mark(searched, mark) {
                Some(at) => (
                    searched[..at].to_vec(),
                    Some(searched[at + mark.len()..].to_vec()),
                ),
                None => {
                    let cut = searched.len() - mark_start_at_end(searched, mark);
                    held = searched[cut..].to_vec();
                    (searched[..cut].to_vec(), None)
                }
            }
        };
        stream.consume(length);
        if !text.is_empty() && !pass(Passed::Piece(text)) {
            return;
        }
        if let Some(after) = after_mark {
            if !pass(Passed::Mark) {
                return;
            }
            marked = true;
            if !after.is_empty() && !pass(Passed::Piece(after)) {
                return;
            }
        }
    }
}

/// Where `mark` starts in `bytes`, if it is there whole: looked for only where its first byte is.
fn find_mark(bytes: &[u8], mark: &[u8]) -> Option<usize> {
    let first = *mark.first()?;
    bytes
        .iter()
        .enumerate()
        .filter(|&(_, &byte)| byte == first)
        .map(|(at, _)| at)
        .find(|&at| bytes[at..].starts_with(mark))
}

/// How many bytes at the end of `bytes` could start `mark`: the longest end of `bytes` that is a
/// start of `mark`, shorter than the mark; looked for only where the first byte of the mark is.
fn mark_start_at_end(bytes: &[u8], mark: &[u8]) -> usize {
    let Some(&first) = mark.first() else {
        return 0;
    };
    let from = bytes.len().saturating_sub(mark.len().saturating_sub(1));
    (from..bytes.len())
        .find(|&at| bytes[at] == first && mark.starts_with(&bytes[at..]))
        .map_or(0, |at| bytes.len() - at)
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

    /// A stream given one byte at a time: the mark of the end, cut at every byte, is still
    /// read whole, and nothing of the text around it is lost or held.
    struct ByteByByte<'b>(&'b [u8]);

    impl Read for ByteByByte<'_> {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            match (self.0.split_first(), into.first_mut()) {
                (Some((&byte, rest)), Some(first)) => {
                    *first = byte;
                    self.0 = rest;
                    Ok(1)
                }
                _ => Ok(0),
            }
        }
    }

    /// What the thread passes on of `stream`, `mark` searched: the text before the mark, whether
    /// it was read, and the text after.
    fn passed_of(stream: impl Read, mark: &[u8]) -> (Vec<u8>, bool, Vec<u8>) {
        let (sender, pieces) = mpsc::channel();
        pass_pieces(stream, mark, &sender);
        drop(sender);
        let (mut before, mut marked, mut after) = (Vec::new(), false, Vec::new());
        for (_, passed) in pieces {
            match passed {
                Passed::Piece(piece) if marked => after.extend(piece),
                Passed::Piece(piece) => before.extend(piece),
                Passed::Mark => marked = true,
            }
        }
        (before, marked, after)
    }

    /// The mark is found whatever the pieces it comes in, given as the mark and never as text;
    /// a start of the mark the stream ends on is text; a second mark is text.
    #[test]
    fn the_mark_of_the_end_is_found_in_any_pieces() {
        let mark = end_mark();
        let mut stream = b"one\ntwo".to_vec();
        stream.extend_from_slice(&mark);
        stream.extend_from_slice(b"left running\n");
        stream.extend_from_slice(&mark);
        let mut second = b"left running\n".to_vec();
        second.extend_from_slice(&mark);
        for given in [
            passed_of(stream.as_slice(), &mark),
            passed_of(ByteByByte(&stream), &mark),
        ] {
            assert_eq!(given, (b"one\ntwo".to_vec(), true, second.clone()));
        }
        let mut cut = b"one\n".to_vec();
        cut.extend_from_slice(&mark[..mark.len() / 2]);
        assert_eq!(passed_of(ByteByByte(&cut), &mark), (cut, false, Vec::new()));
        assert_ne!(end_mark(), mark, "a mark is drawn for each run");
    }

    /// A stream whose first read waits until the command is gone: seen ended and collected by
    /// the reading, which wrote its mark. The thread that reads it reads nothing before the end.
    #[cfg(unix)]
    struct ReadAfterTheEnd {
        stream: io::PipeReader,
        command: String,
        /// Whether the first read came after the end; unset before it.
        after_the_end: std::sync::Arc<std::sync::OnceLock<bool>>,
    }

    #[cfg(unix)]
    impl Read for ReadAfterTheEnd {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            self.after_the_end.get_or_init(|| {
                crate::test_support::waits_for_end(&self.command, COMMAND_END_WAIT)
            });
            self.stream.read(into)
        }
    }

    /// Fixed (structure): the longest a test waits for the command it runs to be gone: only the
    /// bound of a defect.
    #[cfg(unix)]
    const COMMAND_END_WAIT: Duration = Duration::from_secs(60);

    /// What a command wrote before its end is given, however late the thread reads it, with no
    /// grace after the end, and a program it left running holding its stream: the reading reads
    /// up to the mark, then ends at once. The thread is held, by its stream, until the command
    /// was seen ended: a condition, not a duration, so that the test proves the worst order of a
    /// loaded machine on any machine.
    #[cfg(unix)]
    #[test]
    fn what_a_command_wrote_is_given_however_late_its_stream_is_read() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("late-reading")?;
        let left_running = directory.path().join("left-running");
        let _left_running = crate::test_support::StopsWhenDropped(vec![left_running.clone()]);
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg("printf 'one\\ntwo\\n' >&2; sleep 600 & echo $! > \"$1\"")
            .arg("writes")
            .arg(&left_running);
        let after_the_end = std::sync::Arc::new(std::sync::OnceLock::new());
        let end = EndOfReading {
            look_every: Duration::from_millis(1),
            after_end: Duration::ZERO,
        };
        let (text, status) = run_reading_errors_through(
            &mut command,
            end,
            |stream, child| ReadAfterTheEnd {
                stream,
                command: child.id().to_string(),
                after_the_end: std::sync::Arc::clone(&after_the_end),
            },
            |mut reader| {
                let mut text = String::new();
                reader
                    .read_to_string(&mut text)
                    .map_err(Error::io("read", "the error stream"))?;
                Ok(text)
            },
        )?;
        assert!(status.success());
        assert_eq!(text, "one\ntwo\n");
        let first = after_the_end.get().copied();
        assert_eq!(first, Some(true), "the stream was read only after the end");
        assert!(
            std::fs::read_to_string(&left_running)
                .is_ok_and(|number| crate::test_support::process_exists(number.trim())),
            "the program left running still holds the stream"
        );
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
