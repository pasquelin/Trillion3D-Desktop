//! Running the builds of a measure, and telling afterwards what each one rebuilt.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::num::{NonZeroU32, NonZeroU64};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, TryRecvError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use super::layout::{Layout, Tree, remove_if_present, text_of};
use super::{Options, TRIAL_STEP};
use crate::document::Shape;
use crate::error::{Error, FailureOutput, Result};
use crate::process;
use crate::provenance::without_home;
use crate::workspace::Workspace;
#[cfg(any(windows, test))]
use bench_runner::EndedProcess;
#[cfg(any(unix, windows))]
use bench_runner::{ProcessList, ProcessStart};
use serde_json::Value;

/// Cargo configuration key of the directory of intermediate build files.
const BUILD_DIRECTORY_KEY: &str = "build.build-dir";

/// The one character a basic string of TOML refuses bare and a string of JSON leaves bare:
/// the deletion, written as its escape.
const DELETION: (char, &str) = ('\u{7f}', "\\u007F");

/// A text as a basic string of TOML: quoted with the escapes of JSON, which TOML shares (the
/// quote, the backslash and the control characters), and the deletion escaped too.
pub(crate) fn toml_basic_string(text: &str) -> String {
    serde_json::to_string(text)
        .unwrap_or_default()
        .replace(DELETION.0, DELETION.1)
}

/// What asks Cargo to print, as JSON, what a build produced, and to leave the messages
/// of the compiler on the error stream, where the log keeps them readable.
const MESSAGE_FORMAT: &str = "--message-format=json-render-diagnostics";

/// What asks Cargo to write, in the log of the build, each command of the compiler it runs:
/// the priming build, untimed, tells from them the linker the compiler receives.
const VERBOSE: &str = "--verbose";

/// The option of Cargo that sets the color of what it writes: the measure sets it, and refuses
/// it among the arguments of the measured build.
pub(crate) const COLOR_OPTION: &str = "--color";

/// The long option of Cargo that silences its log, which the measure reads (the packages a
/// build compiles, the commands of the compiler).
const QUIET_LONG: &str = "--quiet";
/// The same option, short: alone (`-q`) or among other short options (`-vq`).
const QUIET_SHORT: char = 'q';
/// The short options of `cargo build` that take a value, which may follow them in the same
/// word (`-pquiche`): what follows one in a word is its value, not other options.
const VALUED_SHORT_OPTIONS: &str = "pFjZC";

/// Whether the argument of Cargo `argument` silences its log: `--quiet`, or a word of short
/// options that holds `q` (`-q`, `-vq`) before any option that takes a value. Refused among the
/// arguments of the measured build.
pub(crate) fn silences_cargo(argument: &str) -> bool {
    if argument == QUIET_LONG {
        return true;
    }
    let Some(short) = argument
        .strip_prefix('-')
        .filter(|rest| !rest.starts_with('-'))
    else {
        return false;
    };
    for option in short.chars() {
        if option == QUIET_SHORT {
            return true;
        }
        if VALUED_SHORT_OPTIONS.contains(option) {
            return false;
        }
    }
    false
}

/// The message Cargo prints for each unit it produced.
const ARTIFACT_MESSAGE: &str = "compiler-artifact";

/// Kind of Cargo target of a build script.
const BUILD_SCRIPT_KIND: &str = "custom-build";

/// What a label says of a test.
const TEST_QUALIFIER: &str = "test";

/// What a label says of a build script.
const BUILD_SCRIPT_QUALIFIER: &str = "build script";

/// Kinds of Cargo target that are a library other crates link: a unit of one is named by
/// its crate alone, and the probe function of the incremental measure can be written in it.
pub(super) const LIBRARY_KINDS: &[&str] = &["lib", "rlib", "dylib", "cdylib", "staticlib"];

/// Kind of Cargo target of a procedural-macro crate: a library too, built for the machine
/// that builds.
const PROC_MACRO_KIND: &str = "proc-macro";

/// What starts the identifier of a package that lives at a path, as Cargo writes it. Any
/// other package comes from a registry or a repository, where two versions of it can be
/// built at once.
const PATH_PACKAGE_PREFIX: &str = "path+";

/// Reads the messages a build prints.
const MESSAGES: Shape<'static> = Shape::of("a message printed by `cargo build`");

/// Name of the log of the build that lists the units of a measure.
const PRIMING_STEP: &str = "priming";

/// The extension of what a build wrote on its error stream.
const LOG_EXTENSION: &str = "log";

/// Runs the builds of a measure.
pub(super) struct Builder<'a> {
    /// Where the measure works.
    pub(super) layout: &'a Layout,
    /// What the measure is asked to do.
    pub(super) options: &'a Options,
    /// The Cargo that runs the builds.
    pub(super) cargo: &'a OsStr,
}

impl Builder<'_> {
    /// The measured command: the build of the copy, run from the workspace root and
    /// reading nothing, with the profile of the measure, its own target directory, the
    /// directory of intermediate files pinned to it, and the color of the measure.
    fn command(&self) -> Result<Command> {
        self.command_in(&self.layout.main_tree())
    }

    /// The measured command, for the copy of the workspace `tree`.
    fn command_in(&self, tree: &Tree) -> Result<Command> {
        let target = text_of(&tree.target)?;
        let mut command = Command::new(self.cargo);
        command
            .args(["build", "--profile", &self.options.profile])
            .arg("--manifest-path")
            .arg(&tree.manifest)
            .current_dir(self.layout.root())
            .stdin(Stdio::null())
            .args(["--target-dir", target])
            .args([
                "--config",
                &format!("{BUILD_DIRECTORY_KEY}={}", toml_basic_string(target)),
            ])
            .args([COLOR_OPTION, self.options.cargo_color.name()])
            .args(&self.options.cargo_arguments);
        Ok(command)
    }

    /// The measured command as one types it, with `cargo` for the program: the tool runs
    /// the Cargo that started it, whose place on the machine is not part of a result. The
    /// home directory `home` is written as a label in each word, before the word is quoted.
    pub(super) fn command_line(&self, home: Option<&Path>) -> Result<String> {
        self.command_line_in(&self.layout.main_tree(), home)
    }

    /// [`Builder::command_line`], for the copy of the workspace `tree`.
    pub(super) fn command_line_in(&self, tree: &Tree, home: Option<&Path>) -> Result<String> {
        let command = self.command_in(tree)?;
        let words: Vec<String> = command
            .get_args()
            .map(|word| without_home(&word.to_string_lossy(), home))
            .collect();
        Ok(process::replay_line(&words))
    }

    fn log(&self, step: &str, extension: &str) -> Result<(PathBuf, File)> {
        let path = self.log_path(step, extension);
        let file = File::create(&path).map_err(Error::io("create", &path))?;
        Ok((path, file))
    }

    /// Runs `command` to its end, its error stream sent to the log of `step`, and returns
    /// how long it ran. With a `limit`, a command that runs longer is stopped, with what it
    /// started, and gives no figure.
    ///
    /// The clock is read right before the command starts and right after it ends. The
    /// tool sleeps in between: it reads nothing from the command while it runs, and the
    /// watch of the limit, when there is one, sleeps on its own thread until the limit.
    fn run(&self, step: &str, mut command: Command, limit: Option<Duration>) -> Result<Duration> {
        let (log_path, log) = self.log(step, LOG_EXTENSION)?;
        command.stderr(Stdio::from(log));
        let start = Instant::now();
        let child = command.spawn();
        let tries = Tries {
            attempts: self.options.stop_reads,
            pause: self.options.stop_read_pause,
        };
        let rounds = self.options.stop_rounds;
        let waited = child.and_then(|child| wait_within(child, limit, tries, rounds));
        let elapsed = start.elapsed();
        let (status, stopped) = waited.map_err(process::spawn_error(&command))?;
        if stopped {
            return Err(Error::TrialTimedOut {
                build: step.replace('-', " "),
                seconds: limit.map_or(0, |limit| limit.as_secs()),
            });
        }
        if !status.success() {
            // The log explains the failure; when it cannot be read, its path and the
            // status still do.
            let last_lines = last_lines(
                &log_path,
                self.options.failed_log_lines,
                self.options.log_read_chunk_bytes,
            )
            .unwrap_or_default();
            return Err(process::failure(
                &command,
                status,
                FailureOutput::Log {
                    path: log_path,
                    last_lines,
                },
            ));
        }
        Ok(elapsed)
    }

    /// Runs the measured command of the trial `index` in the copy `tree`, under its log, and
    /// returns how long it took; past the longest time of a trial, it is stopped.
    pub(super) fn timed_build(&self, index: usize, tree: &Tree) -> Result<Duration> {
        let mut command = self.command_in(tree)?;
        command.stdout(Stdio::null());
        let limit = self
            .options
            .trial_timeout
            .map(|seconds| Duration::from_secs(seconds.get()));
        self.run(&trial_step(index), command, limit)
    }

    /// Runs the measured command, under the log of `step`, without timing it.
    pub(super) fn build(&self, step: &str) -> Result<()> {
        let mut command = self.command()?;
        command.stdout(Stdio::null());
        self.run(step, command, None).map(|_| ())
    }

    /// The file of the step `step` with `extension`, among the logs of the measure.
    fn log_path(&self, step: &str, extension: &str) -> PathBuf {
        self.layout
            .path(&self.layout.logs)
            .join(format!("{step}.{extension}"))
    }

    /// The log the timed build of the trial `index` wrote.
    pub(super) fn trial_log(&self, index: usize) -> PathBuf {
        self.log_path(&trial_step(index), LOG_EXTENSION)
    }

    /// Builds without timing, asking Cargo what it produced: the units of the build,
    /// each with its files, and the log of the build, which holds every command of the
    /// compiler. A build that produced nothing is refused: a measure of it would time
    /// nothing.
    pub(super) fn priming_build(&self) -> Result<(Vec<Unit>, String)> {
        let (messages_path, messages) = self.log(PRIMING_STEP, "json")?;
        let mut command = self.command()?;
        command
            .arg(MESSAGE_FORMAT)
            .arg(VERBOSE)
            .stdout(Stdio::from(messages));
        self.run(PRIMING_STEP, command, None)?;
        let text = fs::read_to_string(&messages_path).map_err(Error::io("read", &messages_path))?;
        let log_path = self.log_path(PRIMING_STEP, LOG_EXTENSION);
        let log = fs::read_to_string(&log_path).map_err(Error::io("read", &log_path))?;
        let units = units_of(&text)?;
        if units.is_empty() {
            return Err(super::unexpected(
                "priming build",
                format!(
                    "it built nothing. The measured command is `{}`",
                    self.command_line(None)?
                ),
            ));
        }
        Ok((units, log))
    }

    /// Empties the target directory of the measure.
    pub(super) fn empty_target(&self) -> Result<()> {
        remove_if_present(&self.layout.path(&self.layout.target))
    }
}

/// The name of the step of the timed build of the trial `index`: its log is `trial-<index>`.
fn trial_step(index: usize) -> String {
    format!("{TRIAL_STEP}-{index}")
}

/// Reads the processes of the machine now: `bench_runner::ProcessList::read`, or the listings a
/// test gives.
#[cfg(any(unix, windows))]
type ReadProcesses<'a> = &'a mut dyn FnMut() -> std::result::Result<ProcessList, String>;

/// How the stop of a build reads the processes and signals them: how many times it tries each
/// reading, and each signal `kill` could not be launched for (`dev.build_time.stop_reads`), and
/// the pause between two tries (`dev.build_time.stop_read_pause_ms`).
#[derive(Clone, Copy, Debug)]
struct Tries {
    attempts: NonZeroU32,
    pause: Duration,
}

/// One reading of the processes by `read`, tried up to `tries.attempts` times, a pause of
/// `tries.pause` between two tries, none after the last; none when every try failed.
#[cfg(any(unix, windows))]
fn read_trying(tries: Tries, read: ReadProcesses<'_>) -> Option<ProcessList> {
    for attempt in 0..tries.attempts.get() {
        if attempt > 0 {
            thread::sleep(tries.pause);
        }
        if let Ok(list) = read() {
            return Some(list);
        }
    }
    None
}

/// Whether the build was already waited for by the thread that waits for it: from then on it
/// gets no signal.
type RootWaited<'a> = &'a mut dyn FnMut() -> bool;

/// What one `kill` gave.
#[cfg(unix)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sent {
    /// `kill` signalled every number it was given.
    Reached,
    /// `kill` ran, and could not signal one of its numbers at least (gone, or not ours to
    /// signal); it signalled the others all the same.
    Refused,
    /// `kill` could not be launched: nothing was signalled.
    NotLaunched,
}

/// Sends `signal` to the processes `ids` by `send`, launched again as `tries` says while `kill`
/// cannot be launched: whether it reached them all.
#[cfg(unix)]
fn send_trying(tries: Tries, send: SendSignal<'_>, signal: &str, ids: &[u32]) -> bool {
    for attempt in 0..tries.attempts.get() {
        if attempt > 0 {
            thread::sleep(tries.pause);
        }
        match send(signal, ids) {
            Sent::Reached => return true,
            Sent::Refused => return false,
            Sent::NotLaunched => {}
        }
    }
    false
}

/// Sends a signal to processes: [`signal`], or what a test records.
#[cfg(unix)]
type SendSignal<'a> = &'a mut dyn FnMut(&str, &[u32]) -> Sent;

/// Stops the process `id` and every process it started, at any depth (the compilers Cargo
/// runs). The build stays in the group of processes of the tool, so that Ctrl-C and a stop of
/// the tool reach it too; its tree is read from the list of processes instead. The process `id`
/// is frozen at once, before anything is read, so that it starts nothing more while the list is
/// read; each process read is frozen in turn, and the tree read again until it holds no new one
/// (a frozen process starts no other), then all are stopped at once. No signal goes to a number
/// the system may have given again to another process (`docs/design/workspace.md`, amendment
/// 43). Each reading and each launch of `kill` is tried as `tries` says.
#[cfg(unix)]
fn stop(id: u32, tries: Tries, _rounds: NonZeroU32, root_waited: RootWaited<'_>) {
    stop_tree(id, tries, root_waited, &mut ProcessList::read, &mut signal);
}

/// [`stop`], reading the processes by `read` and sending each signal by `send`.
///
/// The build `id` gets a signal only while `root_waited` has not said it was waited for (once
/// said, it stays said), and, for its end, only when the last reading shows it with the start
/// the first reading gave it. A reading that shows it with another start, or no more, or a build
/// waited for, ends the rounds. Its number is held all along: the tool waits for its end without
/// taking it back ([`wait_within`]).
///
/// A new process of the tree is frozen at the reading that shows it when its parent is frozen
/// (or is the build, frozen first): a frozen parent cannot take back the number of its child,
/// which therefore goes to no other process. Another new process is frozen when two readings in
/// a row list it under the same number with the same start, the second made just before the
/// signal: each reading confirms the one before. A process counts as frozen only when the freeze
/// reached it: when one `kill` for several numbers is refused, the freeze is sent again number by
/// number to those whose number is held (a child of a frozen parent) or that a reading confirmed
/// again after a first refusal; one such freeze refused leaves the process alone for good. A
/// process merely confirmed whose freeze was refused once goes back among the new: the next
/// reading confirms it again before any signal. The reading that shows nothing new is made after
/// the last freeze, and confirms the frozen just before the end. When no reading can be made any
/// more, the frozen are ended as they are: a frozen process does not end by itself, and its
/// parent, frozen or the build, cannot take back its number.
#[cfg(unix)]
fn stop_tree(
    id: u32,
    tries: Tries,
    root_waited: RootWaited<'_>,
    read: ReadProcesses<'_>,
    send: SendSignal<'_>,
) {
    // Once the build was seen waited for, it stays so: the message that says it is read once.
    let mut seen_waited = false;
    let mut waited = || {
        seen_waited = seen_waited || root_waited();
        seen_waited
    };
    if waited() {
        return;
    }
    // The numbers the freeze reached, the build first when it did: only they hold the numbers of
    // their children.
    let mut frozen_numbers = BTreeSet::new();
    if send_trying(tries, send, FREEZE_SIGNAL, &[id]) {
        frozen_numbers.insert(id);
    }
    let mut frozen = BTreeSet::new();
    // The processes a freeze sent to them alone did not reach: never signalled again.
    let mut unreached = BTreeSet::new();
    // The processes merely confirmed whose freeze was refused once, in a group.
    let mut refused_once = BTreeSet::new();
    let mut root_start: Option<ProcessStart> = None;
    let mut before: Option<ProcessList> = None;
    let last = loop {
        let Some(now) = read_trying(tries, read) else {
            break None;
        };
        let tree = now.tree_below(id);
        let root_now = tree.iter().find(|p| p.pid == id).cloned();
        let root_same = match (&root_start, root_now) {
            (None, Some(found)) => {
                root_start = Some(found);
                true
            }
            (Some(seen), Some(found)) => *seen == found,
            (_, None) => false,
        };
        if !root_same || waited() {
            break Some(now);
        }
        let new: BTreeSet<ProcessStart> = tree
            .into_iter()
            .filter(|p| p.pid != id && !frozen.contains(p) && !unreached.contains(p))
            .collect();
        if new.is_empty() {
            break Some(now);
        }
        let held: BTreeSet<ProcessStart> = now
            .born_of(&frozen_numbers)
            .into_iter()
            .filter(|p| new.contains(p))
            .collect();
        let mut to_freeze = held.clone();
        if let Some(before) = &before {
            to_freeze.extend(before.still_as_seen(&new));
        }
        if !to_freeze.is_empty() {
            let numbers: Vec<u32> = to_freeze.iter().map(|p| p.pid).collect();
            if send_trying(tries, send, FREEZE_SIGNAL, &numbers) {
                frozen_numbers.extend(numbers);
                frozen.extend(to_freeze);
            } else {
                let alone = to_freeze.len() == 1;
                for process in to_freeze {
                    if !held.contains(&process) && refused_once.insert(process.clone()) {
                        // Back among the new: the next reading confirms it again.
                        continue;
                    }
                    if !alone && send_trying(tries, send, FREEZE_SIGNAL, &[process.pid]) {
                        frozen_numbers.insert(process.pid);
                        frozen.insert(process);
                    } else {
                        unreached.insert(process);
                    }
                }
            }
        }
        before = Some(now);
    };
    let end_root = !waited()
        && match (&last, &root_start) {
            // No reading made: nothing says the build is another process.
            (None, _) => true,
            (Some(now), Some(start)) => now
                .still_as_seen(&BTreeSet::from([start.clone()]))
                .contains(start),
            (Some(_), None) => false,
        };
    let to_end = match last {
        Some(now) => now.still_as_seen(&frozen),
        // Without a reading, the frozen as they are: their numbers are held.
        None => frozen,
    };
    let numbers: Vec<u32> = end_root
        .then_some(id)
        .into_iter()
        .chain(to_end.iter().map(|p| p.pid).filter(|&pid| pid != id))
        .collect();
    if !numbers.is_empty() {
        // A refusal leaves nothing more to do.
        send_trying(tries, send, STOP_SIGNAL, &numbers);
    }
}

/// The signal that freezes a process, which it cannot ignore.
#[cfg(unix)]
const FREEZE_SIGNAL: &str = "-STOP";

/// The signal that ends a process, frozen or not, which it cannot ignore.
#[cfg(unix)]
const STOP_SIGNAL: &str = "-KILL";

/// Sends `signal` to the processes `ids` by `kill`: what it gave.
#[cfg(unix)]
fn signal(signal: &str, ids: &[u32]) -> Sent {
    match Command::new("kill")
        .arg(signal)
        .arg("--")
        .args(ids.iter().map(u32::to_string))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        Ok(status) if status.success() => Sent::Reached,
        Ok(_) => Sent::Refused,
        Err(_) => Sent::NotLaunched,
    }
}

/// Stops the process `id` and the processes it started. Windows has no signal that freezes a
/// process: the tree is ended in rounds ([`end_tree_in_rounds`]) by `taskkill`. The process `id`
/// is always ended: the tool holds it open, and Windows gives no other process the number of a
/// process held open; whether it was waited for changes nothing.
#[cfg(windows)]
fn stop(id: u32, tries: Tries, rounds: NonZeroU32, _root_waited: RootWaited<'_>) {
    end_tree_in_rounds(
        id,
        rounds,
        tries,
        &mut ProcessList::read,
        &mut |numbers| {
            // A process that cannot be stopped has ended: its build is over.
            let _ = Command::new("taskkill")
                .arg("/F")
                .args(
                    numbers
                        .iter()
                        .flat_map(|pid| ["/PID".to_owned(), pid.to_string()]),
                )
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        },
        &mut windows_time_now,
    );
}

/// Fixed (standard): the units of 100 ns between 1601-01-01, the origin of the times of Windows,
/// and 1970-01-01, the origin of `SystemTime::UNIX_EPOCH`.
#[cfg(windows)]
const WINDOWS_TIME_AT_UNIX_EPOCH: u64 = 116_444_736_000_000_000;

/// Fixed (standard): the nanoseconds of a unit of the times of Windows.
#[cfg(windows)]
const NANOS_A_WINDOWS_TICK: u128 = 100;

/// The time now in the units of the times of creation of the listing of Windows: 100 ns since
/// 1601, in UTC (`ToFileTimeUtc`). A clock before 1970 reads as 1970.
#[cfg(windows)]
fn windows_time_now() -> u64 {
    let since_epoch = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let ticks = u64::try_from(since_epoch.as_nanos() / NANOS_A_WINDOWS_TICK).unwrap_or(u64::MAX);
    WINDOWS_TIME_AT_UNIX_EPOCH.saturating_add(ticks)
}

/// Ends the process `id`, held open, and what descends from it, in rounds, by `end`. At each
/// round, one reading (tried as `tries` says); the first round ends the process `id` and the
/// descendants it shows; each later round ends the new descendants it shows, until a reading
/// shows none, at most `rounds` rounds (`dev.build_time.stop_rounds`). A reading that cannot be made at the first round
/// ends the process `id` alone and the rounds; at a later round, it ends the rounds.
///
/// A descendant is a child of the process `id`, whose number the tool holds, or of a process
/// already ended, at any depth (`bench_runner::ProcessList::descendants_of`): its creation after
/// that of its parent, and, for a parent ended, no later than the instant `clock` gave once its
/// end was sent, which no number given again to another process meets. What a process started
/// between a reading and its end is ended at the next round.
#[cfg(any(windows, test))]
fn end_tree_in_rounds(
    id: u32,
    rounds: NonZeroU32,
    tries: Tries,
    read: ReadProcesses<'_>,
    end: &mut dyn FnMut(&[u32]),
    clock: &mut dyn FnMut() -> u64,
) {
    let mut ended: Vec<EndedProcess> = Vec::new();
    for round in 0..rounds.get() {
        let Some(now) = read_trying(tries, read) else {
            if round == 0 {
                end(&[id]);
            }
            return;
        };
        let new = now.descendants_of(id, &ended);
        let numbers: Vec<u32> = (round == 0)
            .then_some(id)
            .into_iter()
            .chain(new.iter().map(|p| p.pid))
            .collect();
        if numbers.is_empty() {
            return;
        }
        end(&numbers);
        let ended_by = clock();
        ended.extend(
            new.into_iter()
                .map(|start| EndedProcess { start, ended_by }),
        );
    }
}

/// No tool stops a process from outside on this system: the limit is not kept.
#[cfg(not(any(unix, windows)))]
fn stop(_id: u32, _tries: Tries, _rounds: NonZeroU32, _root_waited: RootWaited<'_>) {}

/// Waits for the end of the build `child` without taking it back (`waitid`, `WEXITED` and
/// `WNOWAIT`): its number stays its own, and the system gives it to no other process, until
/// `child.wait()` takes it back. An error when the system cannot wait so; a wait the system
/// interrupted is made again. macOS answers such a wait for a child frozen by a signal too, not
/// only for one that ended (seen by `a_frozen_build_is_not_taken_for_an_ended_one`): an answer
/// that is not an end makes it wait again after a pause of `look_again`, as long as the build is
/// frozen, which the stop of a build makes it for a moment.
#[cfg(unix)]
fn wait_for_the_end_holding_the_number(child: &Child, look_again: Duration) -> io::Result<()> {
    let pid = rustix::process::Pid::from_child(child);
    loop {
        let answer = rustix::io::retry_on_intr(|| {
            rustix::process::waitid(
                rustix::process::WaitId::Pid(pid),
                rustix::process::WaitIdOptions::EXITED | rustix::process::WaitIdOptions::NOWAIT,
            )
        })
        .map_err(io::Error::from)?;
        if answer.is_some_and(|status| status.exited() || status.killed() || status.dumped()) {
            return Ok(());
        }
        thread::sleep(look_again);
    }
}

/// Waits for `child` to end; with a `limit`, stops it once the limit is past, each reading of the
/// processes tried as `tries` says, in `rounds` rounds at most on Windows. Gives its status, and
/// whether it was stopped.
///
/// Under Unix, the end of the build is waited for without taking it back
/// ([`wait_for_the_end_holding_the_number`]); then the thread that stops it is told, it is
/// joined, and only then is the build taken back: its number is its own during the whole stop.
/// When the system cannot wait so, the build is taken back first, as on Windows, where the
/// tool holds the build open and its number is its own anyway.
fn wait_within(
    mut child: Child,
    limit: Option<Duration>,
    tries: Tries,
    rounds: NonZeroU32,
) -> io::Result<(ExitStatus, bool)> {
    let Some(limit) = limit else {
        return child.wait().map(|status| (status, false));
    };
    let id = child.id();
    let (ended, ending) = mpsc::channel::<()>();
    let watch = thread::spawn(move || match ending.recv_timeout(limit) {
        Err(RecvTimeoutError::Timeout) => {
            // Waited for once the waiting thread said so, or once it is gone.
            stop(id, tries, rounds, &mut || {
                !matches!(ending.try_recv(), Err(TryRecvError::Empty))
            });
            true
        }
        Ok(()) | Err(RecvTimeoutError::Disconnected) => false,
    });
    #[cfg(unix)]
    let held = wait_for_the_end_holding_the_number(&child, tries.pause).is_ok();
    #[cfg(not(unix))]
    let held = false;
    let taken_back_first = (!held).then(|| child.wait());
    // The watch is told the build ended; it may have stopped it just before.
    let _ = ended.send(());
    let stopped = watch.join().unwrap_or(false);
    let status = match taken_back_first {
        Some(status) => status,
        None => child.wait(),
    };
    status.map(|status| (status, stopped))
}

/// The last `count` lines of a file, read from its end in pieces of `chunk_bytes` bytes: a
/// long log is not loaded whole.
fn last_lines(path: &Path, count: usize, chunk_bytes: NonZeroU64) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut start = file.metadata()?.len();
    // The pieces read, the last of the file first, and the line breaks they hold.
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    let mut line_breaks = 0;
    // One line more than asked is enough to know where the first one asked starts; a
    // final line break does not start a line.
    while start > 0 && line_breaks <= count {
        let chunk_start = start.saturating_sub(chunk_bytes.get());
        let length = usize::try_from(start - chunk_start).map_err(io::Error::other)?;
        let mut chunk = vec![0; length];
        file.seek(SeekFrom::Start(chunk_start))?;
        file.read_exact(&mut chunk)?;
        line_breaks += chunk.iter().filter(|&&byte| byte == b'\n').count();
        chunks.push(chunk);
        start = chunk_start;
    }
    let tail: Vec<u8> = chunks.into_iter().rev().flatten().collect();
    let text = String::from_utf8_lossy(&tail);
    let lines: Vec<&str> = text.trim_end().lines().collect();
    Ok(lines
        .get(lines.len().saturating_sub(count)..)
        .unwrap_or_default()
        .join("\n"))
}

/// One thing a build compiles: a library, a binary, a test, a build script.
#[derive(Debug)]
pub(super) struct Unit {
    /// What names it in a result. Labels may repeat, for a package built both for the
    /// machine that builds and for the target, or with two sets of features: units are
    /// told apart by their index.
    pub(super) label: String,
    /// The name of its package, as Cargo names it when it compiles it.
    pub(super) package: String,
    /// The manifest of its package.
    pub(super) manifest: PathBuf,
    /// Whether it is a build script.
    pub(super) build_script: bool,
    /// The files the build produces for it.
    files: Vec<PathBuf>,
}

/// A unit of one file, for the tests of what a trial compiled.
#[cfg(test)]
pub(super) fn unit_of_file(file: PathBuf) -> Unit {
    Unit {
        label: file.to_string_lossy().into_owned(),
        package: String::new(),
        manifest: PathBuf::new(),
        build_script: false,
        files: vec![file],
    }
}

/// Reads the units of a build from the messages Cargo printed, one JSON document a line.
fn units_of(messages: &str) -> Result<Vec<Unit>> {
    let mut units = Vec::new();
    for line in messages.lines().filter(|line| !line.trim().is_empty()) {
        let message = MESSAGES.parse(line)?;
        if message.get("reason").and_then(Value::as_str) != Some(ARTIFACT_MESSAGE) {
            continue;
        }
        let manifest = PathBuf::from(MESSAGES.string(&message, "manifest_path")?);
        let package = MESSAGES.string(&message, "package_id")?;
        let target = MESSAGES.field(&message, "target")?;
        let name = MESSAGES.string(target, "name")?;
        let kinds = MESSAGES.strings(target, "kind")?;
        let files = MESSAGES
            .strings(&message, "filenames")?
            .into_iter()
            .map(PathBuf::from)
            .collect();
        let test = message
            .get("profile")
            .and_then(|profile| profile.get("test"))
            == Some(&Value::Bool(true));
        let build_script = kinds.contains(&BUILD_SCRIPT_KIND);
        let package_name =
            package_name(package).ok_or_else(|| MESSAGES.error("package name in `package_id`"))?;
        let label = if build_script {
            // Every build script is named alike: its package names it instead.
            label(package, package_name, &[BUILD_SCRIPT_QUALIFIER])
        } else {
            let mut qualifiers: Vec<&str> = Vec::new();
            if !kinds
                .iter()
                .any(|kind| LIBRARY_KINDS.contains(kind) || *kind == PROC_MACRO_KIND)
            {
                qualifiers.extend(&kinds);
            }
            // A test target already says it is a test.
            if test && !qualifiers.contains(&TEST_QUALIFIER) {
                qualifiers.push(TEST_QUALIFIER);
            }
            label(package, name, &qualifiers)
        };
        units.push(Unit {
            label,
            package: package_name.to_owned(),
            manifest,
            build_script,
            files,
        });
    }
    Ok(units)
}

/// The label of a unit: `name`; the version of its package when it does not live at a
/// path, since two versions can be built at once; and the `qualifiers`, in parentheses:
/// the kind of target when it is not a library, whether it is a test, or that it is a
/// build script.
fn label(package: &str, name: &str, qualifiers: &[&str]) -> String {
    let mut label = name.to_owned();
    if !package.starts_with(PATH_PACKAGE_PREFIX)
        && let Some(version) = version_of(package)
    {
        label.push(' ');
        label.push_str(version);
    }
    if !qualifiers.is_empty() {
        label.push_str(&format!(" ({})", qualifiers.join(", ")));
    }
    label
}

/// The name in the identifier of a package: `…#name@1.2.3`, or, when the name is the last
/// part of the location, as in `path+file:///w/base#1.2.3`, that part.
pub(crate) fn package_name(package: &str) -> Option<&str> {
    let (location, fragment) = package.rsplit_once('#')?;
    if let Some((name, _)) = fragment.rsplit_once('@') {
        return Some(name);
    }
    let location = location.split_once('?').map_or(location, |(path, _)| path);
    location
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
}

/// The version in the identifier of a package: `…#name@1.2.3` or `…#1.2.3`.
fn version_of(package: &str) -> Option<&str> {
    let (_, fragment) = package.rsplit_once('#')?;
    Some(
        fragment
            .rsplit_once('@')
            .map_or(fragment, |(_, version)| version),
    )
}

/// For each unit, the index of the workspace member it belongs to; `None` for a unit of a
/// package from elsewhere.
///
/// A unit belongs to a member when its manifest is the copy of the member's manifest. Its
/// path is compared as Cargo writes it first; only a manifest that ends like the one of a
/// member is resolved, in case Cargo names the copy another way than the tool does.
pub(super) fn members_of_units(
    units: &[Unit],
    snapshot: &Path,
    workspace: &Workspace,
) -> Result<Vec<Option<usize>>> {
    let resolved_snapshot = fs::canonicalize(snapshot).map_err(Error::io("resolve", snapshot))?;
    // Each member: its index, its manifest relative to the root, and the copy of that
    // manifest as the tool names it and resolved.
    let manifests: Vec<(usize, &Path, PathBuf, PathBuf)> = workspace
        .members()
        .iter()
        .enumerate()
        .filter_map(|(index, member)| {
            let relative = member.manifest.strip_prefix(&workspace.root).ok()?;
            Some((
                index,
                relative,
                snapshot.join(relative),
                resolved_snapshot.join(relative),
            ))
        })
        .collect();
    let member_of = |unit: &Unit| {
        // The members whose manifest the unit's ends like: one test per member.
        let candidates: Vec<&(usize, &Path, PathBuf, PathBuf)> = manifests
            .iter()
            .filter(|(_, relative, ..)| unit.manifest.ends_with(relative))
            .collect();
        if let Some(&&(index, ..)) = candidates
            .iter()
            .find(|(_, _, copy, _)| unit.manifest == *copy)
        {
            return Some(index);
        }
        if candidates.is_empty() {
            return None;
        }
        let resolved = fs::canonicalize(&unit.manifest).ok()?;
        candidates
            .iter()
            .find(|(.., resolved_copy)| resolved == *resolved_copy)
            .map(|&&(index, ..)| index)
    };
    Ok(units.iter().map(member_of).collect())
}

/// What tells one version of a file from the next: when it was written, and its size.
/// `None` for a file that does not exist.
type Stamp = Option<(SystemTime, u64)>;

/// Watches the files of the units of a build, to tell what each later build rewrote.
///
/// A build that finds a unit up to date leaves its files alone; a build that compiles it
/// writes them again. Reading this from the files Cargo reported, after the build, costs
/// the build nothing, and relies on nothing of how Cargo arranges its build directory.
///
/// What it cannot see: work that rewrites no file of a unit. A build script that runs
/// again, its library left as it was, is invisible to it; so is a unit compiled again to
/// files of the same size within the resolution of the file times.
pub(super) struct Watch<'a> {
    units: &'a [Unit],
    /// The stamp of every file of every unit, at the last look.
    stamps: Vec<Vec<Stamp>>,
}

impl<'a> Watch<'a> {
    /// Starts watching: looks at the files as they are now.
    pub(super) fn start(units: &'a [Unit]) -> Self {
        Self {
            units,
            stamps: Self::look(units),
        }
    }

    fn look(units: &[Unit]) -> Vec<Vec<Stamp>> {
        let stamp = |file: &PathBuf| {
            let metadata = fs::metadata(file).ok()?;
            Some((metadata.modified().ok()?, metadata.len()))
        };
        units
            .iter()
            .map(|unit| unit.files.iter().map(stamp).collect())
            .collect()
    }

    /// Looks again, and returns the indices of the units rewritten since the last look.
    pub(super) fn rebuilt_since_last_look(&mut self) -> BTreeSet<usize> {
        let stamps = Self::look(self.units);
        let rebuilt = self
            .stamps
            .iter()
            .zip(&stamps)
            .enumerate()
            .filter(|(_, (before, after))| before != after)
            .map(|(index, _)| index)
            .collect();
        self.stamps = stamps;
        rebuilt
    }

    /// The labels of the units at `indices`, sorted.
    pub(super) fn labels(&self, indices: &BTreeSet<usize>) -> Vec<String> {
        let mut labels: Vec<String> = indices
            .iter()
            .filter_map(|&index| self.units.get(index))
            .map(|unit| unit.label.clone())
            .collect();
        labels.sort_unstable();
        labels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{self, TemporaryDirectory};

    const MESSAGES_TEXT: &str = concat!(
        r#"{"reason":"compiler-artifact","package_id":"path+file:///w/crates/alpha#0.1.0","#,
        r#""manifest_path":"/w/crates/alpha/Cargo.toml","#,
        r#""target":{"kind":["lib"],"name":"alpha"},"profile":{"test":false},"#,
        r#""filenames":["/t/libalpha.rlib","/t/libalpha.rmeta"],"fresh":false}"#,
        "\n\n",
        r#"{"reason":"build-script-executed","package_id":"native 0.1.0"}"#,
        "\n",
        r#"{"reason":"compiler-artifact","#,
        r#""package_id":"registry+https://github.com/rust-lang/crates.io-index#native@0.1.0","#,
        r#""manifest_path":"/registry/native-0.1.0/Cargo.toml","#,
        r#""target":{"kind":["custom-build"],"name":"build-script-build"},"#,
        r#""filenames":["/t/build/native/build-script-build"],"fresh":true}"#,
        "\n",
        r#"{"reason":"build-finished","success":true}"#,
        "\n",
    );

    /// The group of processes of `pid`, as `ps` gives it, read through a file as the stop reads
    /// the processes (`bench_runner::output_through_file`): never held by a program that
    /// inherited a pipe.
    #[cfg(unix)]
    fn group_of(pid: u32) -> Option<String> {
        bench_runner::output_through_file(
            "ps",
            Command::new("ps").args(["-o", "pgid=", "-p", &pid.to_string()]),
        )
        .ok()
        .filter(|group| !group.is_empty())
    }

    /// Fixed (test): how many times the stops of the tests try each reading.
    const TRIES: NonZeroU32 = match NonZeroU32::new(3) {
        Some(tries) => tries,
        None => NonZeroU32::MIN,
    };

    /// Fixed (test): how many rounds the stops of the tests make at most on Windows.
    const ROUNDS: NonZeroU32 = match NonZeroU32::new(5) {
        Some(rounds) => rounds,
        None => NonZeroU32::MIN,
    };

    /// The tries of the stops of the tests: [`TRIES`], without a pause.
    fn tries() -> Tries {
        Tries {
            attempts: TRIES,
            pause: Duration::ZERO,
        }
    }

    /// The readings of a stop of a test: `listings`, one a reading, the last one again once they
    /// are used (each written as `parse` reads it, `None` a reading that fails); and how many
    /// readings were made.
    struct Readings<'a> {
        listings: std::slice::Iter<'a, Option<&'a str>>,
        last: Option<&'a str>,
        count: usize,
        parse: fn(&str) -> std::result::Result<ProcessList, String>,
    }

    impl<'a> Readings<'a> {
        /// `listings` written as the listing of `ps` the stop reads on a Unix other than Linux.
        fn of(listings: &'a [Option<&'a str>]) -> Self {
            Self {
                listings: listings.iter(),
                last: None,
                count: 0,
                parse: bench_runner::test_support::process_list,
            }
        }

        /// `listings` written as PowerShell lists the processes on Windows.
        fn of_windows(listings: &'a [Option<&'a str>]) -> Self {
            Self {
                parse: bench_runner::test_support::windows_process_list,
                ..Self::of(listings)
            }
        }

        fn read(&mut self) -> std::result::Result<ProcessList, String> {
            self.count += 1;
            self.last = self.listings.next().copied().unwrap_or(self.last);
            self.last
                .ok_or_else(|| String::from("no listing"))
                .and_then(self.parse)
        }
    }

    /// [`stop_with`], every freeze reaching its processes, the build never waited for.
    #[cfg(unix)]
    fn stop_of(listings: &[Option<&str>]) -> (Vec<(String, Vec<u32>)>, usize) {
        stop_with(listings, None, usize::MAX)
    }

    /// [`stop_as`], `kill` refusing any freeze that holds the number `refused`, as a `kill` that
    /// could not signal one of its numbers, and launched every time.
    #[cfg(unix)]
    fn stop_with(
        listings: &[Option<&str>],
        refused: Option<u32>,
        waited_at: usize,
    ) -> (Vec<(String, Vec<u32>)>, usize) {
        stop_as(listings, waited_at, &mut |signal, ids| {
            if signal == FREEZE_SIGNAL && refused.is_some_and(|number| ids.contains(&number)) {
                Sent::Refused
            } else {
                Sent::Reached
            }
        })
    }

    /// The signals [`stop_tree`] sends when it reads `listings` ([`Readings`]), for the build
    /// numbered 10, each reading tried [`tries`] times, `kill` answering as `answer` says; and
    /// how many readings it made. The waiting thread says once, at the look numbered `waited_at`
    /// (counted from 0), that the build was waited for, as a message read once.
    #[cfg(unix)]
    fn stop_as(
        listings: &[Option<&str>],
        waited_at: usize,
        answer: &mut dyn FnMut(&str, &[u32]) -> Sent,
    ) -> (Vec<(String, Vec<u32>)>, usize) {
        let mut readings = Readings::of(listings);
        let mut looks = 0;
        let mut sent = Vec::new();
        stop_tree(
            10,
            tries(),
            &mut || {
                let now = looks == waited_at;
                looks += 1;
                now
            },
            &mut || readings.read(),
            &mut |signal, ids| {
                sent.push((signal.to_owned(), ids.to_vec()));
                answer(signal, ids)
            },
        );
        (sent, readings.count)
    }

    /// The signals of [`stop_of`].
    #[cfg(unix)]
    fn signals_of_a_stop(listings: &[Option<&str>]) -> Vec<(String, Vec<u32>)> {
        stop_of(listings).0
    }

    /// `signal` sent to `ids`, as [`stop_of`] writes it.
    #[cfg(unix)]
    fn sent(signal: &str, ids: &[u32]) -> (String, Vec<u32>) {
        (signal.to_owned(), ids.to_vec())
    }

    /// The build 10, and its compiler 42, as one reading lists them.
    #[cfg(unix)]
    const BUILD_AND_COMPILER: &str = "10 1 Sat Dec  5 13:40:01 2026\n\
                                      42 10 Sat Dec  5 13:40:01 2026\n";

    /// The build 10, and the number 42 given again to another program, started later, which the
    /// build did not start.
    #[cfg(unix)]
    const NUMBER_GIVEN_AGAIN: &str = "10 1 Sat Dec  5 13:40:01 2026\n\
                                      42 1 Sat Dec  5 13:40:07 2026\n";

    /// The build 10, its compiler 42, and the compiler's child 43.
    #[cfg(unix)]
    const BUILD_AND_GRANDCHILD: &str = "10 1 Sat Dec  5 13:40:01 2026\n\
                                        42 10 Sat Dec  5 13:40:01 2026\n\
                                        43 42 Sat Dec  5 13:40:01 2026\n";

    /// [`BUILD_AND_GRANDCHILD`], 43 ended and its number given to another program, started later.
    #[cfg(unix)]
    const GRANDCHILD_NUMBER_GIVEN_AGAIN: &str = "10 1 Sat Dec  5 13:40:01 2026\n\
                                                 42 10 Sat Dec  5 13:40:01 2026\n\
                                                 43 1 Sat Dec  5 13:40:09 2026\n";

    /// Four generations: the build 10, 42, 43 and 44, each the child of the one before.
    #[cfg(unix)]
    const FOUR_GENERATIONS: &str = "10 1 Sat Dec  5 13:40:01 2026\n\
                                    42 10 Sat Dec  5 13:40:01 2026\n\
                                    43 42 Sat Dec  5 13:40:01 2026\n\
                                    44 43 Sat Dec  5 13:40:01 2026\n";

    #[test]
    #[cfg(unix)]
    fn a_child_of_a_frozen_process_is_frozen_at_the_reading_that_shows_it() {
        let (signals, readings) = stop_of(&[Some(BUILD_AND_COMPILER)]);
        assert_eq!(
            signals,
            [
                sent(FREEZE_SIGNAL, &[10]),
                sent(FREEZE_SIGNAL, &[42]),
                sent(STOP_SIGNAL, &[10, 42]),
            ]
        );
        assert_eq!(readings, 2);
    }

    #[test]
    #[cfg(unix)]
    fn each_reading_confirms_the_one_before() {
        // 42 is held by the build at the first reading; 43 and 44, seen by the first and the
        // second, are confirmed by the second, 43 held by 42 too; the third shows nothing new.
        let (signals, readings) = stop_of(&[Some(FOUR_GENERATIONS)]);
        assert_eq!(
            signals,
            [
                sent(FREEZE_SIGNAL, &[10]),
                sent(FREEZE_SIGNAL, &[42]),
                sent(FREEZE_SIGNAL, &[43, 44]),
                sent(STOP_SIGNAL, &[10, 42, 43, 44]),
            ]
        );
        assert_eq!(readings, 3);
    }

    #[test]
    #[cfg(unix)]
    fn a_number_given_again_before_its_freeze_is_never_signalled() {
        let signals = signals_of_a_stop(&[
            Some(BUILD_AND_GRANDCHILD),
            Some(GRANDCHILD_NUMBER_GIVEN_AGAIN),
        ]);
        assert_eq!(
            signals,
            [
                sent(FREEZE_SIGNAL, &[10]),
                sent(FREEZE_SIGNAL, &[42]),
                sent(STOP_SIGNAL, &[10, 42]),
            ]
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_frozen_number_given_again_before_the_end_is_not_ended() {
        let signals = signals_of_a_stop(&[Some(BUILD_AND_COMPILER), Some(NUMBER_GIVEN_AGAIN)]);
        assert_eq!(
            signals,
            [
                sent(FREEZE_SIGNAL, &[10]),
                sent(FREEZE_SIGNAL, &[42]),
                sent(STOP_SIGNAL, &[10]),
            ]
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_reading_that_fails_is_tried_again() {
        let (signals, readings) = stop_of(&[None, None, Some(BUILD_AND_COMPILER)]);
        assert_eq!(
            signals,
            [
                sent(FREEZE_SIGNAL, &[10]),
                sent(FREEZE_SIGNAL, &[42]),
                sent(STOP_SIGNAL, &[10, 42]),
            ]
        );
        assert_eq!(readings, 4);
    }

    #[test]
    #[cfg(unix)]
    fn the_frozen_are_ended_when_no_reading_can_be_made() {
        let (signals, readings) = stop_of(&[Some(BUILD_AND_COMPILER), None]);
        assert_eq!(
            signals,
            [
                sent(FREEZE_SIGNAL, &[10]),
                sent(FREEZE_SIGNAL, &[42]),
                sent(STOP_SIGNAL, &[10, 42]),
            ]
        );
        assert_eq!(readings, 1 + TRIES.get() as usize);
    }

    #[test]
    #[cfg(unix)]
    fn a_child_of_a_freeze_that_failed_waits_for_its_confirmation() {
        // The freeze of 42 fails: 42 is not frozen, never signalled again, and gets no end; its
        // child 43, first seen at the second reading, is not held by it, and is frozen only once
        // the third reading confirms it.
        let (signals, readings) = stop_with(
            &[Some(BUILD_AND_COMPILER), Some(BUILD_AND_GRANDCHILD)],
            Some(42),
            usize::MAX,
        );
        assert_eq!(
            signals,
            [
                sent(FREEZE_SIGNAL, &[10]),
                sent(FREEZE_SIGNAL, &[42]),
                sent(FREEZE_SIGNAL, &[43]),
                sent(STOP_SIGNAL, &[10, 43]),
            ]
        );
        assert_eq!(readings, 4);
        // Without a reading after it either.
        let (signals, _) = stop_with(&[Some(BUILD_AND_COMPILER), None], Some(42), usize::MAX);
        assert_eq!(signals.last(), Some(&sent(STOP_SIGNAL, &[10])));
    }

    /// The build 10, and two children of it, 42 and 44.
    #[cfg(unix)]
    const BUILD_AND_TWO_COMPILERS: &str = "10 1 Sat Dec  5 13:40:01 2026\n\
                                           42 10 Sat Dec  5 13:40:01 2026\n\
                                           44 10 Sat Dec  5 13:40:01 2026\n";

    #[test]
    #[cfg(unix)]
    fn a_failed_group_freeze_is_sent_again_number_by_number() {
        // One `kill` for 42 and 44 fails on 42: sent again alone, 44 is reached and frozen, 42
        // is not; only the frozen get the end, so none is left frozen without one.
        let (signals, _) = stop_with(&[Some(BUILD_AND_TWO_COMPILERS)], Some(42), usize::MAX);
        assert_eq!(
            signals,
            [
                sent(FREEZE_SIGNAL, &[10]),
                sent(FREEZE_SIGNAL, &[42, 44]),
                sent(FREEZE_SIGNAL, &[42]),
                sent(FREEZE_SIGNAL, &[44]),
                sent(STOP_SIGNAL, &[10, 44]),
            ]
        );
    }

    /// The build 10 shown with another start, its number given again, and 42 as before.
    #[cfg(unix)]
    const BUILD_GIVEN_AGAIN: &str = "10 1 Sat Dec  5 13:40:09 2026\n\
                                     42 10 Sat Dec  5 13:40:01 2026\n";

    #[test]
    #[cfg(unix)]
    fn a_build_already_waited_for_gets_no_signal() {
        let (signals, readings) = stop_with(&[Some(BUILD_AND_COMPILER)], None, 0);
        assert!(signals.is_empty(), "{signals:?}");
        assert_eq!(readings, 0);
    }

    #[test]
    #[cfg(unix)]
    fn a_build_waited_for_during_the_stop_gets_no_end() {
        // The third look sees the build waited for: the rounds end, and the frozen 42, confirmed
        // by the last reading, alone gets the end.
        let (signals, _) = stop_with(&[Some(BUILD_AND_COMPILER)], None, 2);
        assert_eq!(
            signals,
            [
                sent(FREEZE_SIGNAL, &[10]),
                sent(FREEZE_SIGNAL, &[42]),
                sent(STOP_SIGNAL, &[42]),
            ]
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_build_shown_with_another_start_gets_no_end() {
        let (signals, _) = stop_with(
            &[Some(BUILD_AND_COMPILER), Some(BUILD_GIVEN_AGAIN)],
            None,
            usize::MAX,
        );
        assert_eq!(
            signals,
            [
                sent(FREEZE_SIGNAL, &[10]),
                sent(FREEZE_SIGNAL, &[42]),
                sent(STOP_SIGNAL, &[42]),
            ]
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_kill_that_could_not_be_launched_is_launched_again() {
        // The first freeze of the build cannot be launched: it is launched again, reaches the
        // build, whose child 42 is then held and frozen at the first reading.
        let mut launches = 0;
        let (signals, _) = stop_as(&[Some(BUILD_AND_COMPILER)], usize::MAX, &mut |_, _| {
            launches += 1;
            if launches == 1 {
                Sent::NotLaunched
            } else {
                Sent::Reached
            }
        });
        assert_eq!(
            signals,
            [
                sent(FREEZE_SIGNAL, &[10]),
                sent(FREEZE_SIGNAL, &[10]),
                sent(FREEZE_SIGNAL, &[42]),
                sent(STOP_SIGNAL, &[10, 42]),
            ]
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_process_merely_confirmed_and_refused_is_confirmed_again_before_a_signal_alone() {
        // The build is not reached, so nothing is held: 42 and 43 are frozen only once confirmed.
        // Their freeze, refused for 43, is not sent again at once: both go back among the new,
        // the next reading confirms them again, and only then is it sent number by number.
        let (signals, _) = stop_as(
            &[Some(BUILD_AND_GRANDCHILD)],
            usize::MAX,
            &mut |signal, ids| {
                if signal == FREEZE_SIGNAL && (ids.contains(&10) || ids.contains(&43)) {
                    Sent::Refused
                } else {
                    Sent::Reached
                }
            },
        );
        assert_eq!(
            signals,
            [
                sent(FREEZE_SIGNAL, &[10]),
                sent(FREEZE_SIGNAL, &[42, 43]),
                sent(FREEZE_SIGNAL, &[42, 43]),
                sent(FREEZE_SIGNAL, &[42]),
                sent(FREEZE_SIGNAL, &[43]),
                sent(STOP_SIGNAL, &[10, 42]),
            ]
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_frozen_build_is_not_taken_for_an_ended_one() -> Result<()> {
        let mut child = Command::new("sleep")
            .arg(FROZEN_BUILD_SLEEP_SECONDS.to_string())
            .stdin(Stdio::null())
            .spawn()
            .map_err(Error::io("start", Path::new("sleep")))?;
        assert_eq!(signal(FREEZE_SIGNAL, &[child.id()]), Sent::Reached);
        let (told, waiting) = mpsc::channel();
        let id = child.id();
        thread::scope(|scope| {
            let child = &child;
            scope.spawn(move || {
                let _ = told.send(wait_for_the_end_holding_the_number(
                    child,
                    FROZEN_BUILD_LOOK_AGAIN,
                ));
            });
            // Frozen, it has not ended: the wait does not return.
            let early = waiting.recv_timeout(FROZEN_BUILD_LOOK);
            assert!(early.is_err(), "{early:?}");
            assert_eq!(signal(STOP_SIGNAL, &[id]), Sent::Reached);
            let ended = waiting.recv_timeout(FROZEN_BUILD_END_WAIT);
            assert!(matches!(ended, Ok(Ok(()))), "{ended:?}");
        });
        let status = child
            .wait()
            .map_err(Error::io("wait", Path::new("sleep")))?;
        assert!(!status.success());
        Ok(())
    }

    /// Fixed (test): how long the frozen build of the test sleeps, in seconds: far past the test,
    /// which ends it.
    #[cfg(unix)]
    const FROZEN_BUILD_SLEEP_SECONDS: u64 = 120;

    /// Fixed (test): how long the test looks whether the wait for a frozen build returns: long
    /// enough for a wait that takes a freeze for an end to return.
    #[cfg(unix)]
    const FROZEN_BUILD_LOOK: Duration = Duration::from_millis(500);

    /// Fixed (test): the pause of the waits of the tests between two answers that are not an
    /// end: short beside [`FROZEN_BUILD_LOOK`].
    #[cfg(unix)]
    const FROZEN_BUILD_LOOK_AGAIN: Duration = Duration::from_millis(10);

    /// Fixed (test): the bound of the wait for the end of a build the test ended: the bound of a
    /// defect, never reached.
    #[cfg(unix)]
    const FROZEN_BUILD_END_WAIT: Duration = Duration::from_secs(30);

    #[test]
    #[cfg(unix)]
    fn the_end_of_a_build_is_waited_for_with_its_number_held() -> Result<()> {
        let mut child = Command::new("sh")
            .args(["-c", "exit 7"])
            .stdin(Stdio::null())
            .spawn()
            .map_err(Error::io("start", Path::new("sh")))?;
        let waited = wait_for_the_end_holding_the_number(&child, FROZEN_BUILD_LOOK_AGAIN);
        assert!(waited.is_ok(), "{waited:?}");
        // Ended, not taken back: the system still lists it under its number.
        let listed = ProcessList::read()
            .map(|list| list.tree_below(child.id()))
            .unwrap_or_default();
        assert!(listed.iter().any(|p| p.pid == child.id()), "{listed:?}");
        let status = child.wait().map_err(Error::io("wait", Path::new("sh")))?;
        assert_eq!(status.code(), Some(7));
        Ok(())
    }

    /// The ends [`end_tree_in_rounds`] sends for the build 10 when it reads `listings`
    /// ([`Readings::of_windows`]), the clock giving 200, then 400, then 600 and so on, each time
    /// an end was sent.
    fn rounds_of(listings: &[Option<&str>]) -> Vec<Vec<u32>> {
        let mut readings = Readings::of_windows(listings);
        let mut ends = Vec::new();
        let mut time = 0;
        end_tree_in_rounds(
            10,
            ROUNDS,
            tries(),
            &mut || readings.read(),
            &mut |numbers| ends.push(numbers.to_vec()),
            &mut || {
                time += 200;
                time
            },
        );
        ends
    }

    /// The build 10, created at 100, and its compiler 42, created at 150, as PowerShell lists
    /// them.
    const WINDOWS_BUILD_AND_COMPILER: &str = "10 4 100\n42 10 150\n";

    #[test]
    fn what_a_tree_starts_before_its_end_is_ended_at_the_next_round() {
        // 43, created by 42 at 180, between the first reading and the end of 42 (by 200), is
        // ended at the second round; the third reading shows nothing new.
        let compiler_left_a_child = "43 42 180\n";
        assert_eq!(
            rounds_of(&[
                Some(WINDOWS_BUILD_AND_COMPILER),
                Some(compiler_left_a_child),
                Some(compiler_left_a_child),
            ]),
            [vec![10, 42], vec![43]]
        );
        // A reading that cannot be made at the first round, in any of its tries: the build
        // alone, and no more round.
        // A child of the build shown by a later reading is not ended: the rounds have ended.
        assert_eq!(
            rounds_of(&[None, None, None, Some("44 10 300\n")]),
            [vec![10]]
        );
    }

    #[test]
    fn a_child_of_a_number_given_again_is_not_of_the_tree() {
        // 42, ended by 200, its number given to another program created at 300, whose child 99
        // was created at 350: listed or not, that other program is no parent of the tree.
        let given_again_listed = "42 7 300\n99 42 350\n";
        let given_again_gone = "99 42 350\n";
        for later in [given_again_listed, given_again_gone] {
            assert_eq!(
                rounds_of(&[Some(WINDOWS_BUILD_AND_COMPILER), Some(later)]),
                [vec![10, 42]],
                "{later:?}"
            );
        }
        // A child created before its parent is not its child either.
        assert_eq!(
            rounds_of(&[Some(WINDOWS_BUILD_AND_COMPILER), Some("98 42 120\n")]),
            [vec![10, 42]]
        );
    }

    #[test]
    fn the_rounds_stop_at_their_bound() {
        // A tree that starts a new child at every round, each created just before its parent's
        // end (the clock gives 200 at the first end, 400 at the second…): five rounds, no more.
        let listings: Vec<String> = (0..8_u32)
            .map(|round| {
                let (parent, created) = if round == 0 {
                    (10, 150)
                } else {
                    (40 + round, 200 * round - 10)
                };
                format!("{} {parent} {created}\n", 41 + round)
            })
            .collect();
        let listings: Vec<Option<&str>> = listings.iter().map(|l| Some(l.as_str())).collect();
        assert_eq!(rounds_of(&listings).len(), ROUNDS.get() as usize);
    }

    #[test]
    #[cfg(unix)]
    fn a_reading_waits_its_pause_between_two_tries() {
        let pause = Duration::from_millis(PAUSE_OF_THE_TEST_MS);
        let tries = Tries {
            attempts: TRIES,
            pause,
        };
        let mut failures = 2;
        let started = Instant::now();
        let read = read_trying(tries, &mut || {
            if failures > 0 {
                failures -= 1;
                return Err(String::from("no listing"));
            }
            bench_runner::test_support::process_list(BUILD_AND_COMPILER)
        });
        assert!(read.is_some());
        // Two failures, two pauses: never less.
        assert!(started.elapsed() >= pause * 2, "{:?}", started.elapsed());
    }

    /// Fixed (test): the pause between two tries of the test of the pause, in milliseconds: long
    /// enough to be seen, short beside the test.
    #[cfg(unix)]
    const PAUSE_OF_THE_TEST_MS: u64 = 20;

    #[test]
    #[cfg(unix)]
    fn a_list_that_cannot_be_read_ends_the_build_alone() {
        let (signals, readings) = stop_of(&[None]);
        assert_eq!(
            signals,
            [sent(FREEZE_SIGNAL, &[10]), sent(STOP_SIGNAL, &[10])]
        );
        assert_eq!(readings, TRIES.get() as usize);
    }

    /// What `run` gives with a builder of the workspace of the tests, its directory of logs
    /// made, for a test that runs commands through it.
    fn builder_in<T>(
        directory: &TemporaryDirectory,
        options: &Options,
        run: impl FnOnce(&Builder<'_>) -> T,
    ) -> Result<T> {
        let workspace = crate::build_time::fixture::described(directory)?;
        let layout = Layout::locate(&workspace, directory.path(), options)?;
        layout.claim()?;
        let builder = Builder {
            layout: &layout,
            options,
            cargo: OsStr::new(process::CARGO_PROGRAM),
        };
        Ok(run(&builder))
    }

    /// A build that starts a process of its own and outlives its limit, run as the measure
    /// runs a timed build: it stays in the group of the tool (Ctrl-C reaches it), and stopping
    /// it at the limit stops what it started.
    ///
    /// Robust under load, by conditions rather than durations (M. Fowler, « Eradicating
    /// Non-Determinism in Tests », martinfowler.com/articles/nonDeterminism.html): the child is
    /// waited for until it is gone, with a bound far above any passing wait; and a stand-in
    /// stopped before it said its group and its child proves nothing: it is run again with a
    /// limit twice as long (`test_support::with_doubling_limit`).
    #[test]
    #[cfg(unix)]
    fn a_build_past_its_limit_is_stopped_with_what_it_started() -> Result<()> {
        test_support::with_doubling_limit(|limit| {
            let directory = TemporaryDirectory::create("stop-tree")?;
            let group_file = directory.path().join("group");
            let child_file = directory.path().join("child");
            let child_part = directory.path().join("child.part");
            let mut child = test_support::StopsWhenDropped(vec![child_file.clone(), child_part]);
            let options = crate::build_time::fixture::options(crate::build_time::Measure::Cold)?;
            let outcome = builder_in(&directory, &options, |builder| {
                // A stand-in for Cargo: says its group, starts a child far longer than the limit,
                // says its number, and waits for it. Each file is written whole, then renamed:
                // one there is one said entirely.
                let mut command = Command::new("sh");
                command
                    .arg("-c")
                    .arg(format!(
                        "ps -o pgid= -p $$ > \"$1.part\"; mv \"$1.part\" \"$1\"; \
                         sleep {} & echo $! > \"$2.part\"; mv \"$2.part\" \"$2\"; wait",
                        test_support::LEFT_RUNNING_SECONDS
                    ))
                    .arg("stand-in")
                    .arg(&group_file)
                    .arg(&child_file)
                    .stdin(Stdio::null());
                builder.run("trial-1", command, Some(Duration::from_secs(limit)))
            })?;
            assert!(
                matches!(outcome, Err(Error::TrialTimedOut { .. })),
                "{outcome:?}"
            );
            let said = child_file.exists();
            // A child it started, stopped with it, is gone; then its number, maybe another's
            // already, is not stopped.
            if let Err(still) = child.waits_gone(test_support::LEFT_RUNNING_END_WAIT) {
                panic!("the child of the stand-in ({still}) still runs");
            }
            if !said {
                // Stopped before it said its child: too slow a machine for this limit.
                return Ok(None);
            }
            // In the group of the tool: Ctrl-C, sent to the group, reaches it.
            let group = fs::read_to_string(&group_file).map_err(Error::io("read", &group_file))?;
            assert_eq!(Some(group.trim().to_owned()), group_of(std::process::id()));
            Ok(Some(()))
        })
    }

    /// The measured command, written to be run again: a path under the system's temporary
    /// folder through its variable, as the command that replays the measure writes it.
    #[test]
    fn the_measured_command_writes_the_temporary_folder_by_its_variable() -> Result<()> {
        let directory = TemporaryDirectory::create("measured-command")?;
        let elsewhere = TemporaryDirectory::create("measured-command-builds")?;
        let mut options = crate::build_time::fixture::options(crate::build_time::Measure::Cold)?;
        options.build_directory = Some(elsewhere.path().join("b"));
        let line = builder_in(&directory, &options, |builder| builder.command_line(None))??;
        assert!(line.starts_with("cargo build "), "{line}");
        assert!(line.contains("\"${TMPDIR"), "{line}");
        assert!(
            !bench_runner::hide_personal(&line).contains("<temp>"),
            "{line}"
        );
        Ok(())
    }

    #[test]
    fn tells_an_argument_that_silences_cargo() {
        for silencing in ["-q", "--quiet", "-vq", "-qv", "-rvq"] {
            assert!(silences_cargo(silencing), "{silencing}");
        }
        // A `q` in the value of a short option, a long option, or no option at all.
        for kept in [
            "-pquiche",
            "-vpquiche",
            "-Fquick",
            "--quick",
            "-v",
            "q",
            "-",
            "--",
        ] {
            assert!(!silences_cargo(kept), "{kept}");
        }
    }

    /// One message of a unit, for the tests of labels.
    fn artifact(package: &str, name: &str, kind: &str, test: bool) -> String {
        format!(
            r#"{{"reason":"compiler-artifact","package_id":"{package}","manifest_path":"/m/Cargo.toml","target":{{"kind":["{kind}"],"name":"{name}"}},"profile":{{"test":{test}}},"filenames":[]}}"#
        )
    }

    #[test]
    fn reads_the_units_of_a_build() -> Result<()> {
        let units = units_of(MESSAGES_TEXT)?;
        let [alpha, native] = units.as_slice() else {
            panic!("expected two units, got {units:?}");
        };
        assert_eq!(alpha.label, "alpha");
        assert_eq!(alpha.manifest, Path::new("/w/crates/alpha/Cargo.toml"));
        assert!(!alpha.build_script);
        assert_eq!(
            alpha.files,
            [
                Path::new("/t/libalpha.rlib"),
                Path::new("/t/libalpha.rmeta")
            ]
        );
        assert_eq!(native.label, "native 0.1.0 (build script)");
        assert!(native.build_script);
        Ok(())
    }

    #[test]
    fn names_a_unit_by_its_target_and_qualifiers() -> Result<()> {
        let leaf = "path+file:///w/crates/leaf#0.0.0";
        let old = "registry+https://github.com/rust-lang/crates.io-index#dep@1.0.0";
        let new = "registry+https://github.com/rust-lang/crates.io-index#dep@2.1.0";
        let messages = [
            artifact(leaf, "leaf", "lib", false),
            artifact(leaf, "leaf", "bin", false),
            artifact(leaf, "leaf", "lib", true),
            artifact(leaf, "leaf", "bin", true),
            artifact(old, "dep", "lib", false),
            artifact(new, "dep", "lib", false),
            // An integration test says once that it is a test.
            artifact(leaf, "flow", "test", true),
            // A procedural-macro crate is a library.
            artifact(leaf, "macros", "proc-macro", false),
            // Build scripts are named by their package, wherever it lives.
            artifact(leaf, "build-script-build", "custom-build", false),
            artifact(
                "path+file:///w/a/core#alpha@0.1.0",
                "build-script-build",
                "custom-build",
                false,
            ),
            artifact(
                "path+file:///w/b/core#beta@0.1.0",
                "build-script-build",
                "custom-build",
                false,
            ),
        ]
        .join("\n");
        let labels: Vec<String> = units_of(&messages)?
            .into_iter()
            .map(|unit| unit.label)
            .collect();
        assert_eq!(
            labels,
            [
                "leaf",
                "leaf (bin)",
                "leaf (test)",
                "leaf (bin, test)",
                "dep 1.0.0",
                "dep 2.1.0",
                "flow (test)",
                "macros",
                "leaf (build script)",
                "alpha (build script)",
                "beta (build script)",
            ]
        );
        Ok(())
    }

    #[test]
    fn refuses_messages_with_another_shape() {
        assert!(matches!(units_of("not json"), Err(Error::Json { .. })));
        let package = r#""package_id":"path+file:///m#0.0.0""#;
        for message in [
            r#"{"reason":"compiler-artifact"}"#.to_owned(),
            format!(
                r#"{{"reason":"compiler-artifact",{package},"manifest_path":"/m","target":{{"kind":["lib"]}},"filenames":[]}}"#
            ),
            format!(
                r#"{{"reason":"compiler-artifact",{package},"manifest_path":"/m","target":{{"kind":["lib"],"name":"a"}},"filenames":[1]}}"#
            ),
        ] {
            assert!(
                matches!(units_of(&message), Err(Error::UnexpectedShape { .. })),
                "{message}"
            );
        }
    }

    #[test]
    fn reads_the_last_lines_of_a_log_from_its_end() -> Result<()> {
        let directory = TemporaryDirectory::create("last-lines")?;
        let lines: Vec<String> = (0..5_000).map(|line| format!("line {line}")).collect();
        directory.write("log", &format!("{}\n", lines.join("\n")))?;
        let path = directory.path().join("log");
        let settings = crate::settings::BuildTimeSettings::default();
        let shown = settings.shown_log_lines();
        let chunk = settings.log_chunk()?;
        let read = |count| last_lines(&path, count, chunk).map_err(Error::io("read", &path));
        assert_eq!(read(2)?, "line 4998\nline 4999");
        assert_eq!(read(1)?, "line 4999");
        directory.write("log", "only\n")?;
        assert_eq!(read(shown)?, "only");
        // No line break at the end.
        directory.write("log", "first\nsecond")?;
        assert_eq!(read(1)?, "second");
        // A character of two bytes across the boundary of two pieces read.
        let piece = usize::try_from(chunk.get()).unwrap_or_default();
        let before = "x".repeat(piece);
        directory.write("log", &format!("{before}\né{}\n", "y".repeat(piece - 2)))?;
        assert_eq!(read(1)?, format!("é{}", "y".repeat(piece - 2)));
        directory.write("log", "")?;
        assert_eq!(read(shown)?, "");
        Ok(())
    }

    #[test]
    fn finds_the_member_of_each_unit() -> Result<()> {
        let directory = TemporaryDirectory::create("members-of-units")?;
        // Two members whose manifests end alike, `core` and `x/core`, their copies, and a
        // manifest of neither.
        for manifest in [
            "root/core/Cargo.toml",
            "root/x/core/Cargo.toml",
            "snap/core/Cargo.toml",
            "snap/x/core/Cargo.toml",
            "elsewhere/core/Cargo.toml",
        ] {
            directory.write(manifest, "")?;
        }
        let root = directory.path().join("root");
        let member = |name: &str, manifest: &str| crate::workspace::Member {
            name: name.to_owned(),
            manifest: root.join(manifest),
            declared_layer: None,
            targets: Vec::new(),
            path_dependencies: Vec::new(),
        };
        let workspace = Workspace::new(
            root.clone(),
            root.join("target"),
            vec![
                member("core", "core/Cargo.toml"),
                member("xcore", "x/core/Cargo.toml"),
            ],
            Vec::new(),
        );
        let unit = |manifest: PathBuf| Unit {
            label: String::new(),
            package: String::new(),
            manifest,
            build_script: false,
            files: Vec::new(),
        };
        let snapshot = directory.path().join("snap");
        // Cargo may name the copy through another path than the tool: here, a link, where
        // the system has them.
        #[cfg(unix)]
        let through_link = {
            let link = directory.path().join("link");
            std::os::unix::fs::symlink(&snapshot, &link).map_err(Error::io("link", &link))?;
            vec![(unit(link.join("x/core/Cargo.toml")), Some(1))]
        };
        #[cfg(not(unix))]
        let through_link = Vec::new();
        let (units, expected): (Vec<Unit>, Vec<Option<usize>>) = [
            (unit(snapshot.join("x/core/Cargo.toml")), Some(1)),
            (unit(snapshot.join("core/Cargo.toml")), Some(0)),
            (
                unit(directory.path().join("elsewhere/core/Cargo.toml")),
                None,
            ),
        ]
        .into_iter()
        .chain(through_link)
        .unzip();
        assert_eq!(members_of_units(&units, &snapshot, &workspace)?, expected);
        Ok(())
    }

    #[test]
    fn tells_which_units_were_rewritten() -> Result<()> {
        let directory = TemporaryDirectory::create("watch")?;
        directory.write("first.rlib", "one")?;
        directory.write("second.rlib", "one")?;
        let unit = |label: &str, files: &[&str]| Unit {
            label: label.to_owned(),
            package: label.to_owned(),
            manifest: PathBuf::new(),
            build_script: false,
            files: files
                .iter()
                .map(|file| directory.path().join(file))
                .collect(),
        };
        let units = [
            unit("second", &["second.rlib"]),
            unit("first", &["first.rlib", "first.rmeta"]),
        ];
        let mut watch = Watch::start(&units);
        assert!(watch.rebuilt_since_last_look().is_empty());

        // A file written again, with another size: its unit was rebuilt.
        directory.write("second.rlib", "one more")?;
        let rebuilt = watch.rebuilt_since_last_look();
        assert_eq!(watch.labels(&rebuilt), ["second"]);
        assert!(watch.rebuilt_since_last_look().is_empty());

        // A file that appears counts too; labels come out sorted.
        directory.write("first.rmeta", "new")?;
        directory.write("second.rlib", "again, longer")?;
        let rebuilt = watch.rebuilt_since_last_look();
        assert_eq!(watch.labels(&rebuilt), ["first", "second"]);
        Ok(())
    }
}
