//! Running the external programs the tool relies on: Cargo, the compiler, git, and the
//! tools of the system.

use std::env;
use std::ffi::{CStr, OsStr, OsString};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, BufRead, BufReader, PipeWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use crate::cargo_configuration::{CargoConfiguration, cargo_home};
use crate::error::{Error, FailureOutput, Result};
use crate::words::{PROGRESS_STREAM, action};

/// Environment variable through which Cargo tells a program it runs which Cargo to call.
const CARGO_VARIABLE: &str = "CARGO";

/// Name under which Cargo is looked up when no Cargo started the tool.
pub const CARGO_PROGRAM: &str = "cargo";

/// Environment variable that names the compiler Cargo runs, when it is not the one on the
/// path.
const COMPILER_VARIABLE: &str = "RUSTC";

/// The key of the configuration of Cargo that names it.
const COMPILER_KEY: &[&str] = &["build", "rustc"];

/// Name under which the compiler is looked up otherwise.
const COMPILER_PROGRAM: &str = "rustc";

/// The program the environment variable `variable` names, or `default`, found on the path,
/// when the variable is not set.
fn program_of(variable: &str, default: &str) -> OsString {
    env::var_os(variable).unwrap_or_else(|| OsString::from(default))
}

/// Writes one line on `progress`, the stream on which a command of the tool says what it does.
pub fn say(progress: &mut dyn Write, line: &str) -> Result<()> {
    writeln!(progress, "{line}").map_err(Error::io(action::WRITE, PROGRESS_STREAM))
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
    /// The longest the mark of the end is waited for once written: only the bound of a defect,
    /// a mark a system did not keep whole. Past it, the reading goes on as past the mark, and
    /// says it ([`ReadErrors::mark_missed`]).
    pub mark_wait: Duration,
}

/// What the reading of the error stream of a command gave ([`run_reading_errors`]).
#[derive(Debug)]
pub struct ReadErrors<T> {
    /// What the reading gave.
    pub read: T,
    /// The status the command ended with.
    pub status: ExitStatus,
    /// Whether the mark of the end did not come within `mark_wait`: what the command wrote
    /// last may be missing, which the caller says.
    pub mark_missed: bool,
}

/// Fixed (format): what opens the mark the tool writes on the error stream of a command once it
/// saw it ended: the byte 0, which no text writes and which the search of the mark looks for,
/// then the name of the mark; a number drawn for each run follows, so that no program writes
/// the same.
const END_MARK_HEAD: &[u8] = b"\0t3dd-seen-ended-";

/// Fixed (format): what closes the mark of the end of a command, after its number.
const END_MARK_TAIL: &[u8] = b"\0";

/// Fixed (format): how many hexadecimal digits write the number of the mark, between its head
/// and its tail: 128 bits, four bits a digit.
const END_MARK_DIGITS: usize = 32;

/// Fixed (format): how many draws of 64 bits, each from the hashing of the standard library,
/// make the number of the mark: two, for its 128 bits.
const END_MARK_DRAWS: usize = 2;

/// A mark of the end of a command no program writes: its head, a number of 128 bits drawn for
/// this run by the hashing of the standard library, whose keys are random, and its tail. Far
/// shorter than the least write a pipe keeps whole on a POSIX system (`PIPE_BUF`, 512 bytes at
/// least).
fn end_mark() -> Vec<u8> {
    let draw = || RandomState::new().hash_one(std::process::id());
    let mut mark = END_MARK_HEAD.to_vec();
    let digits = END_MARK_DIGITS / END_MARK_DRAWS;
    for _ in 0..END_MARK_DRAWS {
        mark.extend_from_slice(format!("{:0digits$x}", draw()).as_bytes());
    }
    mark.extend_from_slice(END_MARK_TAIL);
    mark
}

/// Runs `command` to its end, its standard input closed and its error stream given to `read` as
/// it comes: what `read` gave, the status the command ended with ([`run_with`]), and whether the
/// mark of its end came. The end of the command decides: a thread reads the pipe; the command
/// is looked at every `end.look_every` while the stream says nothing. Once it is seen ended, the
/// tool writes a mark on the stream, through a copy of its writing end it kept, and the stream
/// is read up to that mark: everything the command wrote before its end comes before it in the
/// pipe, and is given, however late the thread reads, whatever `end.after_end`. Past the mark,
/// the stream is still read until its end, at most `end.after_end`: a program the command left
/// running, which holds the stream, never holds the caller longer; the thread still held by such
/// a program is left to it. A mark that does not come within `end.mark_wait` (a system that cut
/// it among the writes of a program left running) is given up, and the result says it. A thread
/// the system does not give, or a pipe it does not give, fails the call.
///
/// The way of the standard library (`Child::wait_with_output`) reads a stream to its end, which
/// a program left running holding it delays without bound; a bound alone, from the end of the
/// command, loses what the thread had not read yet on a loaded machine. The mark makes the end of
/// what the command wrote a fact read in the stream, not a duration.
pub fn run_reading_errors<T>(
    command: &mut Command,
    end: EndOfReading,
    read: impl FnOnce(&mut StreamReader<'_>) -> Result<T>,
) -> Result<ReadErrors<T>> {
    run_reading_errors_through(command, end, |stream, _| stream, read)
}

/// [`run_reading_errors`], the thread reading what `wrap` makes of the reading end of the pipe
/// once the child started, given the flag the reading raises once it wrote the mark: the reading
/// end itself, but for a test that holds it back.
///
/// The command is given another stream once it started, or could not: it holds its copy of the
/// writing end until then, and the stream would never end while it does, nor would the writing
/// end be let go while the caller keeps the command.
fn run_reading_errors_through<S: Read + Send + 'static, T>(
    command: &mut Command,
    end: EndOfReading,
    wrap: impl FnOnce(io::PipeReader, &Arc<AtomicBool>) -> S,
    read: impl FnOnce(&mut StreamReader<'_>) -> Result<T>,
) -> Result<ReadErrors<T>> {
    let (stream, writer) =
        io::pipe().map_err(Error::io(action::OPEN, "a pipe for the error stream"))?;
    let kept = writer.try_clone().map_err(Error::io(
        action::COPY,
        "the writing end of the error stream",
    ))?;
    command.stderr(writer);
    let ran = run_with(command, |command, child| {
        command.stderr(Stdio::null());
        let written = Arc::new(AtomicBool::new(false));
        let stream = wrap(stream, &written);
        let mut reader = StreamReader::reading(stream, kept, written, child, end)?;
        let read = read(&mut reader)?;
        Ok((read, reader.mark_missed))
    });
    // A command that could not start still holds the writing end it was given.
    command.stderr(Stdio::null());
    let ((read, mark_missed), status) = ran?;
    Ok(ReadErrors {
        read,
        status,
        mark_missed,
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
        .map_err(Error::io(action::WAIT_FOR, describe(command)))?;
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
    /// The command was seen ended and its mark written at that instant: the stream is read up
    /// to it, at most `mark_wait` from it.
    ToTheMark(Instant),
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
    /// How the child is looked at, and how long the stream is read to and past the mark.
    end: EndOfReading,
    /// The copy of the writing end of the stream the tool kept, and the mark it writes there
    /// once it sees the child ended; given up then.
    marker: Option<(PipeWriter, Vec<u8>)>,
    /// Raised before the mark is written: the thread looks for it only from then on.
    written: Arc<AtomicBool>,
    /// Where the reading is.
    reading: Reading,
    /// Whether the mark did not come within `mark_wait`.
    mark_missed: bool,
}

impl<'c> StreamReader<'c> {
    /// The reading of `stream`, the error stream of `child`, by a thread of its own, the tool
    /// holding `kept`, a copy of its writing end, and raising `written` before it writes the
    /// mark. A thread the system does not give fails it.
    fn reading(
        stream: impl Read + Send + 'static,
        kept: PipeWriter,
        written: Arc<AtomicBool>,
        child: &'c mut Child,
        end: EndOfReading,
    ) -> Result<Self> {
        let mark = end_mark();
        let (sender, pieces) = mpsc::channel();
        let searched = mark.clone();
        let searching = Arc::clone(&written);
        std::thread::Builder::new()
            .spawn(move || pass_pieces(stream, &searched, &searching, &sender))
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
            written,
            reading: Reading::Running,
            mark_missed: false,
        })
    }

    /// Raises the flag the thread reads, writes the mark of the end on the stream and gives up
    /// the writing end the tool kept: the stream is then read up to the mark. A mark that cannot
    /// be written (the thread no longer reads) leaves the reading past it at once, bounded by
    /// `after_end`.
    fn mark_the_end(&mut self) {
        // Raised before the write: whatever the thread reads after it may hold the mark, nothing
        // it read before does.
        self.written.store(true, Ordering::SeqCst);
        // Read before the write, which waits while the pipe is full: the bound of the mark
        // counts that wait too, without cutting it, since nothing interrupts `write_all`.
        let at = Instant::now();
        let written = self
            .marker
            .take()
            .is_some_and(|(mut kept, mark)| kept.write_all(&mark).is_ok());
        self.reading = if written {
            Reading::ToTheMark(at)
        } else {
            Reading::PastTheMark(Instant::now())
        };
    }

    /// The next piece, or `None` at the end of the stream, or once the mark was read
    /// `after_end` ago and every piece the thread passed on was given.
    fn next_piece(&mut self) -> io::Result<Option<Vec<u8>>> {
        loop {
            // How long the thread is waited for.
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
                    self.end.look_every
                }
                // Everything the command wrote comes before the mark: waited for whatever it
                // takes the thread to read it, but for a mark a system did not keep whole.
                Reading::ToTheMark(at) => match left_of(self.end.mark_wait, at) {
                    Some(left) => left,
                    None => {
                        self.mark_missed = true;
                        self.reading = Reading::PastTheMark(Instant::now());
                        continue;
                    }
                },
                Reading::PastTheMark(at) => match left_of(self.end.after_end, at) {
                    Some(left) => left,
                    // Past the mark long enough: what still holds the stream is not the command.
                    // What the thread read already is given first, then the reading ends.
                    None => {
                        self.reading = Reading::Closed(Instant::now());
                        continue;
                    }
                },
            };
            match self.pieces.recv_timeout(wait) {
                Ok((_, Passed::Piece(piece))) => return Ok(Some(piece)),
                Ok((_, Passed::Mark)) => self.reading = Reading::PastTheMark(Instant::now()),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
            }
        }
    }
}

/// What is left of `bound` counted from `from`; `None` once nothing is.
fn left_of(bound: Duration, from: Instant) -> Option<Duration> {
    bound
        .checked_sub(from.elapsed())
        .filter(|left| !left.is_zero())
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

/// What the search of the mark makes of a piece read: the text before the mark and, when the
/// mark is there whole, where what follows it starts; otherwise, where the end that could start
/// the mark starts, held back for the next piece.
enum Split {
    Mark { text_end: usize, after: usize },
    NoMark { held_from: usize },
}

/// Where the mark is in `bytes`, or what of their end could start it.
fn split_at_mark(bytes: &[u8], mark: &[u8]) -> Split {
    match find_mark(bytes, mark) {
        Some(at) => Split::Mark {
            text_end: at,
            after: at + mark.len(),
        },
        None => Split::NoMark {
            held_from: bytes.len() - mark_start_at_end(bytes, mark),
        },
    }
}

/// Reads `stream` to its end, each piece the system gives passed to `sender`, and `mark`, the
/// first time it comes once `written` is raised, passed as the mark, never as text; stops early
/// when no one reads any more. A read the system interrupts is read again; any other error of
/// the stream ends it as its end would.
///
/// Before `written` is raised, nothing read can hold the mark: each piece is passed as it is,
/// unsearched. From then on, until the mark, the end of a piece that could start it is held back
/// and passed as a piece of its own when the next one shows it is text; only the joint, that end
/// and the first bytes of the next piece, is put together, and the search looks for the byte 0
/// the mark opens with by the search of the standard library (`CStr::from_bytes_until_nul`, a
/// `memchr`), then compares the mark there.
fn pass_pieces(
    stream: impl Read,
    mark: &[u8],
    written: &AtomicBool,
    sender: &Sender<(Instant, Passed)>,
) {
    let mut stream = BufReader::new(stream);
    // An end of the last piece that could start the mark, while it is still awaited.
    let mut held: Vec<u8> = Vec::new();
    let mut searching = false;
    let mut marked = false;
    let pass = |passed: Passed| sender.send((Instant::now(), passed)).is_ok();
    // Passes the text, then, when the mark was found, the mark and what follows it.
    let pass_split = |text: &[u8], after: Option<&[u8]>| -> bool {
        (text.is_empty() || pass(Passed::Piece(text.to_vec())))
            && after.is_none_or(|after| {
                pass(Passed::Mark) && (after.is_empty() || pass(Passed::Piece(after.to_vec())))
            })
    };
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
        // Read after the read returned: a piece that holds the mark was read after it was raised.
        searching = searching || written.load(Ordering::SeqCst);
        let going_on = if marked || !searching {
            pass(Passed::Piece(read.to_vec()))
        } else {
            let mut from = 0;
            let mut going_on = true;
            if !held.is_empty() {
                // The joint: a mark that starts in what was held ends in the first bytes read.
                let joint_end = read.len().min(mark.len() - 1);
                let mut joint = std::mem::take(&mut held);
                let held_length = joint.len();
                joint.extend_from_slice(&read[..joint_end]);
                match split_at_mark(&joint, mark) {
                    Split::Mark { text_end, after } if text_end < held_length => {
                        going_on = pass_split(&joint[..text_end], Some(&joint[after..]))
                            && pass_split(&read[joint_end..], None);
                        marked = true;
                        from = length;
                    }
                    // A short read: the joint is all that was read.
                    Split::NoMark { held_from } if joint_end == read.len() => {
                        going_on = pass_split(&joint[..held_from], None);
                        held = joint[held_from..].to_vec();
                        from = length;
                    }
                    // What was held is text: passed as a piece of its own.
                    _ => going_on = pass_split(&joint[..held_length], None),
                }
            }
            if going_on && from < length {
                let rest = &read[from..];
                going_on = match split_at_mark(rest, mark) {
                    Split::Mark { text_end, after } => {
                        marked = true;
                        pass_split(&rest[..text_end], Some(&rest[after..]))
                    }
                    Split::NoMark { held_from } => {
                        held = rest[held_from..].to_vec();
                        pass_split(&rest[..held_from], None)
                    }
                };
            }
            going_on
        };
        stream.consume(length);
        if !going_on {
            return;
        }
    }
}

/// Where the byte 0 first is in `bytes`, by the search of the standard library.
fn first_nul(bytes: &[u8]) -> Option<usize> {
    CStr::from_bytes_until_nul(bytes)
        .ok()
        .map(CStr::count_bytes)
}

/// Where each byte 0 of `bytes` is, from `from` on.
fn nuls_from(bytes: &[u8], from: usize) -> impl Iterator<Item = usize> + '_ {
    let next = move |from: usize| {
        bytes
            .get(from..)
            .and_then(first_nul)
            .map(|found| from + found)
    };
    std::iter::successors(next(from), move |&at| next(at + 1))
}

/// Where `mark`, which opens with the byte 0, starts in `bytes`, if it is there whole: looked for
/// only where a byte 0 is.
fn find_mark(bytes: &[u8], mark: &[u8]) -> Option<usize> {
    nuls_from(bytes, 0).find(|&at| bytes[at..].starts_with(mark))
}

/// How many bytes at the end of `bytes` could start `mark`, which opens with the byte 0: the
/// longest end of `bytes` that is a start of `mark`, shorter than the mark; looked for only
/// where a byte 0 is, among the last bytes.
fn mark_start_at_end(bytes: &[u8], mark: &[u8]) -> usize {
    let tail_from = bytes.len().saturating_sub(mark.len().saturating_sub(1));
    nuls_from(bytes, tail_from)
        .find(|&at| mark.starts_with(&bytes[at..]))
        .map_or(0, |at| bytes.len() - at)
}

/// What the commands read of the machine: whether a variable is set in the environment, the
/// Cargo that builds, the lock of the machine, the root of the repository and the folder of data
/// of the person. Those of the process, but for a test, which replaces them so that neither the
/// environment, the lock of its machine, the repository it runs in nor the folders of its person
/// are read.
#[derive(Clone, Debug)]
pub struct Surroundings {
    /// Whether a variable is set in the environment.
    pub is_set: bench_runner::VariableTest,
    /// The Cargo that builds and runs a bench.
    pub cargo: OsString,
    /// The lock of the machine (`bench_runner::machine_lock()`).
    pub machine_lock: PathBuf,
    /// The root of the repository that holds the folder the tool was started from: the root
    /// `project` of the storage of the tool, and the repository whose settings the commands
    /// `dev.setting.*` read and write; none outside a repository. Read at its first use only.
    pub repository: RepositoryRoot,
    /// The folder of data of the person, as the one reading of the folders of the person gives
    /// it (`t3dd_user_folders`), never guessed: the reserve of the kept copies of the tool lies
    /// under it; none when the system gives none.
    pub data_folder: Option<PathBuf>,
}

impl Surroundings {
    /// Those of the process: the repository read at its first use, never before.
    pub fn of_the_process() -> Self {
        Self {
            is_set: crate::settings::set_in_environment,
            cargo: cargo_program(),
            machine_lock: bench_runner::machine_lock(),
            repository: RepositoryRoot::of_folder(env::current_dir()),
            data_folder: t3dd_user_folders::read_user_folders().data,
        }
    }
}

/// Fixed (format): the entry that marks the top of a git repository, a folder or a file.
const GIT_ENTRY: &str = ".git";

/// The root of the repository the tool works on, read once, at its first use, so that a start
/// that runs no command of the repository (the catalogue, the help) never reads it: that of a
/// folder, by the rule of the root of the workspace (the top of its git repository), kept once
/// read for every copy of the surroundings.
#[derive(Clone, Debug)]
pub struct RepositoryRoot(Arc<RootReading>);

/// The folder a root is read from, and the root once read.
#[derive(Debug)]
struct RootReading {
    /// The folder; why it could not be known.
    start: std::result::Result<PathBuf, String>,
    /// The root once read: none outside a repository; why it could not be read.
    root: OnceLock<std::result::Result<Option<PathBuf>, String>>,
}

impl RepositoryRoot {
    /// The root of the repository that holds `start`, the folder the tool was started from,
    /// read at its first use.
    pub fn of_folder(start: io::Result<PathBuf>) -> Self {
        Self(Arc::new(RootReading {
            start: start.map_err(|error| format!("the current folder cannot be read: {error}")),
            root: OnceLock::new(),
        }))
    }

    /// A root given, never read: that of a test, or none.
    #[cfg(test)]
    pub fn given(root: Option<PathBuf>) -> Self {
        Self(Arc::new(RootReading {
            start: Err(String::new()),
            root: OnceLock::from(Ok(root)),
        }))
    }

    /// The root; none outside a work tree: no folder above the start holds `.git`, or the start
    /// lies inside the `.git` of a repository, its store, where git gives no root; why it could
    /// not be read otherwise (the current folder unread, git absent or refusing the
    /// repository), never taken for « outside a repository ». The git of the tool never takes
    /// `GIT_DIR` nor `GIT_WORK_TREE` (`git`, the one git command): the root is that of the folder
    /// the tool was started from, which the `.git` it looks for says.
    pub fn read(&self) -> std::result::Result<Option<PathBuf>, String> {
        self.0
            .root
            .get_or_init(|| {
                let start = self.0.start.as_ref().map_err(Clone::clone)?;
                // The nearest folder that holds `.git` is a work tree; a folder named `.git`
                // met before it is the store of a repository, where git gives no root (a work
                // tree made under a store still holds its own `.git`, met first).
                let in_a_work_tree = start
                    .ancestors()
                    .find_map(|folder| {
                        if folder.join(GIT_ENTRY).exists() {
                            Some(true)
                        } else if folder.file_name().is_some_and(|name| name == GIT_ENTRY) {
                            Some(false)
                        } else {
                            None
                        }
                    })
                    .unwrap_or(false);
                if !in_a_work_tree {
                    return Ok(None);
                }
                repository_root(start)
                    .map(Some)
                    .map_err(|error| error.to_string())
            })
            .clone()
    }

    /// Whether the root was read, or given, already.
    #[cfg(test)]
    pub fn was_read(&self) -> bool {
        self.0.root.get().is_some()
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

/// A command that runs, from `root`, the compiler Cargo would run there: the one `RUSTC` names,
/// else the one the configuration of Cargo gives (`build.rustc`), given by the values `given` of
/// `--config` first, else the one found on the path.
pub fn compiler(root: &Path, given: &[&str]) -> Result<Command> {
    let configuration = CargoConfiguration::read(root, cargo_home().as_deref(), given)?;
    let program = compiler_program(&configuration, &|name| env::var(name).ok());
    let mut command = Command::new(program);
    command.current_dir(root);
    Ok(command)
}

/// The compiler [`compiler`] runs, `variable` giving the variables of the environment.
fn compiler_program(
    configuration: &CargoConfiguration,
    variable: &dyn Fn(&str) -> Option<String>,
) -> OsString {
    configuration
        .program(COMPILER_VARIABLE, COMPILER_KEY, variable)
        .unwrap_or_else(|| OsString::from(COMPILER_PROGRAM))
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

/// The lines of `output`, each as it comes, without its end: what a command writes may hold
/// bytes that are no text (the name of a file, the output of a test), which are read as the
/// mark of an unknown character, never a failure to read.
pub fn output_lines(
    output: impl std::io::BufRead,
) -> impl Iterator<Item = std::io::Result<String>> {
    output.split(b'\n').map(|line| {
        line.map(|line| {
            let line = line.strip_suffix(b"\r").unwrap_or(&line);
            String::from_utf8_lossy(line).into_owned()
        })
    })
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
///
/// The line is for a POSIX shell on every system, Windows among them: the tools of the
/// repository already run there in the Bash that comes with Git, and a result reads the same
/// wherever it was measured. `cmd.exe` and PowerShell do not read it.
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

    /// The compiler is the one Cargo takes: `RUSTC`, else `CARGO_BUILD_RUSTC`, else `build.rustc`
    /// of a configuration file, else the one of the path.
    #[test]
    fn the_compiler_is_the_one_cargo_takes() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("compiler");
        let program = |set: &[(&str, &str)]| -> Result<OsString> {
            let configuration = CargoConfiguration::read(directory.path(), None, &[])?;
            Ok(compiler_program(&configuration, &|name| {
                set.iter()
                    .find(|(variable, _)| *variable == name)
                    .map(|(_, value)| (*value).to_owned())
            }))
        };
        let of_cargo = ("CARGO_BUILD_RUSTC", "of-cargo");
        assert_eq!(program(&[("RUSTC", "own"), of_cargo])?, "own");
        assert_eq!(program(&[of_cargo])?, "of-cargo");
        directory.write(".cargo/config.toml", "build.rustc = \"of-a-file\"\n");
        assert_eq!(program(&[of_cargo])?, "of-cargo");
        assert_eq!(program(&[])?, "of-a-file");
        directory.write(".cargo/config.toml", "");
        assert_eq!(program(&[])?, COMPILER_PROGRAM);
        Ok(())
    }

    /// A stream given in pieces of `size` bytes at most: the mark of the end, cut anywhere, is
    /// still read whole, and nothing of the text around it is lost or held.
    struct InPieces<'b> {
        left: &'b [u8],
        size: usize,
    }

    impl Read for InPieces<'_> {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            let count = self.size.min(into.len()).min(self.left.len());
            let (piece, rest) = self.left.split_at(count);
            into[..count].copy_from_slice(piece);
            self.left = rest;
            Ok(count)
        }
    }

    /// What the thread passes on of `stream`, `mark` searched once `written` is raised: the text
    /// before the mark, whether it was read, and the text after.
    fn passed_of(stream: impl Read, mark: &[u8], written: bool) -> (Vec<u8>, bool, Vec<u8>) {
        let (sender, pieces) = mpsc::channel();
        pass_pieces(stream, mark, &AtomicBool::new(written), &sender);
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

    /// The mark is found whatever the pieces it comes in, given as the mark and never as text,
    /// with a byte 0 of text before it and starts of it in the text; a start of the mark the
    /// stream ends on is text; a second mark is text; before the flag of the mark written,
    /// nothing is searched.
    #[test]
    fn the_mark_of_the_end_is_found_in_any_pieces() {
        let mark = end_mark();
        let mut before = b"one\0two".to_vec();
        before.extend_from_slice(&mark[..mark.len() / 2]);
        before.extend_from_slice(b"\nthree");
        let mut stream = before.clone();
        stream.extend_from_slice(&mark);
        stream.extend_from_slice(b"left running\n");
        stream.extend_from_slice(&mark);
        let mut second = b"left running\n".to_vec();
        second.extend_from_slice(&mark);
        let sizes = [
            1,
            2,
            3,
            mark.len() - 1,
            mark.len(),
            mark.len() + 1,
            stream.len(),
        ];
        for size in sizes {
            let given = passed_of(
                InPieces {
                    left: &stream,
                    size,
                },
                &mark,
                true,
            );
            assert_eq!(given, (before.clone(), true, second.clone()), "{size}");
        }
        let mut cut = b"one\n".to_vec();
        cut.extend_from_slice(&mark[..mark.len() / 2]);
        for size in sizes {
            let given = passed_of(InPieces { left: &cut, size }, &mark, true);
            assert_eq!(given, (cut.clone(), false, Vec::new()), "{size}");
        }
        assert_eq!(
            passed_of(stream.as_slice(), &mark, false),
            (stream.clone(), false, Vec::new())
        );
        assert_ne!(end_mark(), mark, "a mark is drawn for each run");
    }

    /// All that `reader` gives, as text.
    #[cfg(unix)]
    fn read_all(reader: &mut StreamReader<'_>) -> Result<String> {
        let mut text = String::new();
        reader
            .read_to_string(&mut text)
            .map_err(Error::io(action::READ, "the error stream"))?;
        Ok(text)
    }

    /// A stream whose first read waits until the reading raised the flag of the mark written,
    /// once it saw the command ended: the thread that reads it reads nothing before the end.
    #[cfg(unix)]
    struct ReadAfterTheEnd<R> {
        stream: R,
        written: Arc<AtomicBool>,
        /// Whether the first read came after the mark was written; unset before it.
        after_the_end: Arc<std::sync::OnceLock<bool>>,
    }

    #[cfg(unix)]
    impl<R: Read> Read for ReadAfterTheEnd<R> {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            self.after_the_end.get_or_init(|| {
                t3dd_base::test_support::until_within(DEFECT_WAIT, FLAG_LOOK_EVERY, &mut || {
                    self.written.load(Ordering::SeqCst)
                })
            });
            self.stream.read(into)
        }
    }

    /// Fixed (test): the longest a test of the reading waits for what it waits for: only
    /// the bound of a defect, far below the sleep of the program a command leaves running, so
    /// that a defect fails the test long before that program ends.
    #[cfg(unix)]
    const DEFECT_WAIT: Duration = Duration::from_secs(30);

    /// Fixed (test): how long a test waits between two looks at the flag of the mark.
    #[cfg(unix)]
    const FLAG_LOOK_EVERY: Duration = Duration::from_millis(1);

    /// A command of the tests that writes `text` on its error stream, then leaves running a
    /// program that holds it, whose number goes to `left_running`.
    #[cfg(unix)]
    fn writes_and_leaves_running(text: &str, left_running: &Path) -> Command {
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg(format!(
                "printf '{text}' >&2; sleep {} & echo $! > \"$1\"",
                crate::test_support::LEFT_RUNNING_SECONDS
            ))
            .arg("writes")
            .arg(left_running);
        command
    }

    /// What a command wrote before its end is given, however late the thread reads it, with no
    /// grace after the end, and a program it left running holding its stream: the reading reads
    /// up to the mark, then ends at once. The thread is held, by its stream, until the reading
    /// wrote the mark: a flag, not a duration, so that the test proves the worst order of a
    /// loaded machine on any machine.
    #[cfg(unix)]
    #[test]
    fn what_a_command_wrote_is_given_however_late_its_stream_is_read() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("late-reading");
        let left_running = directory.path().join("left-running");
        let mut guard = crate::test_support::StopsWhenDropped(vec![left_running.clone()]);
        let mut command = writes_and_leaves_running("one\\ntwo\\n", &left_running);
        let after_the_end = Arc::new(std::sync::OnceLock::new());
        let end = EndOfReading {
            look_every: FLAG_LOOK_EVERY,
            after_end: Duration::ZERO,
            mark_wait: DEFECT_WAIT,
        };
        let first = Arc::clone(&after_the_end);
        let ran = crate::test_support::within(DEFECT_WAIT, &mut guard, || {
            run_reading_errors_through(
                &mut command,
                end,
                |stream, written| ReadAfterTheEnd {
                    stream,
                    written: Arc::clone(written),
                    after_the_end: first,
                },
                read_all,
            )
        })?;
        assert!(ran.status.success());
        assert_eq!(ran.read, "one\ntwo\n");
        assert!(!ran.mark_missed);
        let first = after_the_end.get().copied();
        assert_eq!(first, Some(true), "the stream was read only after the end");
        assert!(
            std::fs::read_to_string(&left_running)
                .is_ok_and(|number| crate::test_support::process_exists(number.trim())),
            "the program left running still holds the stream"
        );
        Ok(())
    }

    /// A stream whose bytes 0 are left out: the mark never comes whole, as on a system that cut
    /// it among the writes of a program left running.
    #[cfg(unix)]
    struct WithoutNul<R>(R);

    #[cfg(unix)]
    impl<R: Read> Read for WithoutNul<R> {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            loop {
                let count = self.0.read(into)?;
                let mut kept = 0;
                for at in 0..count {
                    if into[at] != 0 {
                        into[kept] = into[at];
                        kept += 1;
                    }
                }
                // A read of nothing but bytes 0 is not the end of the stream.
                if kept > 0 || count == 0 {
                    return Ok(kept);
                }
            }
        }
    }

    /// Fixed (test): the bound of the mark in the test of a mark that does not come: a few
    /// seconds, far below the bound of the run, so that the reading ends by it.
    #[cfg(unix)]
    const MISSED_MARK_WAIT: Duration = Duration::from_secs(2);

    /// A mark that does not come is waited for at most its bound: the reading goes on past it as
    /// past the mark, ends, and the result says it; what it gives was written, nothing invented.
    /// What the command wrote is not promised once the mark is missed: the thread is held until
    /// the mark is written, and what it reads after the bound is not waited for.
    #[cfg(unix)]
    #[test]
    fn a_mark_that_does_not_come_is_given_up_and_said() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("mark-missed");
        let left_running = directory.path().join("left-running");
        let mut guard = crate::test_support::StopsWhenDropped(vec![left_running.clone()]);
        let mut command = writes_and_leaves_running("one\\n", &left_running);
        let end = EndOfReading {
            look_every: FLAG_LOOK_EVERY,
            after_end: Duration::ZERO,
            mark_wait: MISSED_MARK_WAIT,
        };
        let ran = crate::test_support::within(DEFECT_WAIT, &mut guard, || {
            run_reading_errors_through(
                &mut command,
                end,
                |stream, written| {
                    WithoutNul(ReadAfterTheEnd {
                        stream,
                        written: Arc::clone(written),
                        after_the_end: Arc::new(std::sync::OnceLock::new()),
                    })
                },
                read_all,
            )
        })?;
        assert!(ran.status.success());
        assert!(ran.mark_missed);
        // Nothing invented: a start of what was written, the text then the mark without its
        // bytes 0, its number in hexadecimal.
        let mut written = "one\n".to_owned();
        written.push_str(&String::from_utf8_lossy(&END_MARK_HEAD[1..]));
        let given = ran.read.as_str();
        let invented = if given.len() <= written.len() {
            !written.starts_with(given)
        } else {
            !given.starts_with(&written)
                || given.len() - written.len() > END_MARK_DIGITS
                || !given[written.len()..]
                    .chars()
                    .all(|digit| digit.is_ascii_hexdigit())
        };
        assert!(!invented, "{given:?}");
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
