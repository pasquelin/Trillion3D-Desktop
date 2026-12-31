//! Running the builds of a measure, and telling afterwards what each one rebuilt.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::num::{NonZeroU32, NonZeroU64};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use super::conditions::BUILD_DIRECTORY_KEY;
use super::layout::{Layout, Tree, remove_if_present, text_of};
use super::{LOG_EXTENSION, Options, TRIAL_STEP, unexpected};
use crate::document::Shape;
use crate::error::{Error, FailureOutput, Result};
use crate::process;
use crate::provenance::without_home;
use crate::words::action;
use crate::workspace::{PROC_MACRO_KIND, Workspace};
#[cfg(any(windows, test))]
use bench_runner::EndedProcess;
#[cfg(any(unix, windows))]
use bench_runner::{ProcessList, ProcessStart};
#[cfg(unix)]
use rustix::process::Signal;
use serde_json::Value;
use t3dd_process_transport::TreeHeld;

/// The option of Cargo that names the target directory: the measure sets it, and refuses it
/// among the arguments of the measured build.
pub(crate) const TARGET_DIRECTORY_OPTION: &str = "--target-dir";

/// The variable of Cargo that silences it, and the value that lets it speak whatever its
/// configuration files ask: the measure reads what it says.
const SPEAKING: (&str, &str) = ("CARGO_TERM_QUIET", "false");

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
pub(crate) const MESSAGE_FORMAT: &str = "--message-format=json-render-diagnostics";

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
pub(crate) const BUILD_SCRIPT_KIND: &str = "custom-build";

/// What a label says of a test.
const TEST_QUALIFIER: &str = "test";

/// What a label says of a build script.
const BUILD_SCRIPT_QUALIFIER: &str = "build script";

/// Kinds of Cargo target that are a library other crates link: a unit of one is named by
/// its crate alone, and the probe function of the incremental measure can be written in it.
pub(super) const LIBRARY_KINDS: &[&str] = &["lib", "rlib", "dylib", "cdylib", "staticlib"];

/// What starts the identifier of a package that lives at a path, as Cargo writes it. Any
/// other package comes from a registry or a repository, where two versions of it can be
/// built at once.
const PATH_PACKAGE_PREFIX: &str = "path+";

/// Reads the messages Cargo prints for a build or an analysis, one JSON document a line.
pub(crate) const MESSAGES: Shape<'static> = Shape::of("a message printed by Cargo");

/// One unit Cargo produced or took again, as its `compiler-artifact` message says: the one
/// reading of that message, for the measures of the build and for the proof of the shipped
/// build.
pub(crate) struct Artifact<'m> {
    /// The manifest of its package.
    pub(crate) manifest: &'m str,
    /// The identifier of its package.
    pub(crate) package_id: &'m str,
    /// The name of its target.
    pub(crate) target: &'m str,
    /// The kinds of its target.
    pub(crate) kinds: Vec<&'m str>,
    /// The files the build produced for it.
    pub(crate) files: Vec<&'m str>,
    /// Whether it is built as a test.
    pub(crate) test: bool,
    /// The program it is, when it is one.
    pub(crate) executable: Option<&'m str>,
}

/// The unit `message` reports; `None` for a message of another reason. A `compiler-artifact`
/// message that lacks a member, or holds one of another type, is an error, never skipped.
pub(crate) fn artifact_of(message: &Value) -> Result<Option<Artifact<'_>>> {
    if message.get("reason").and_then(Value::as_str) != Some(ARTIFACT_MESSAGE) {
        return Ok(None);
    }
    let target = MESSAGES.field(message, "target")?;
    Ok(Some(Artifact {
        manifest: MESSAGES.string(message, "manifest_path")?,
        package_id: MESSAGES.string(message, "package_id")?,
        target: MESSAGES.string(target, "name")?,
        kinds: MESSAGES.strings(target, "kind")?,
        files: MESSAGES.strings(message, "filenames")?,
        test: message
            .get("profile")
            .and_then(|profile| profile.get("test"))
            == Some(&Value::Bool(true)),
        executable: message.get("executable").and_then(Value::as_str),
    }))
}

/// Name of the log of the build that lists the units of a measure.
const PRIMING_STEP: &str = "priming";

/// Waits, on the thread that watches a build, until the longest time given is past or the
/// receiver is told that the build ended: whether the time passed first. The clock of the
/// limit of a trial: [`limit_passes`] outside the tests, which give one that passes when the
/// build has done what they look at.
pub(super) type LimitClock<'a> = &'a (dyn Fn(Duration, &Receiver<()>) -> bool + Sync);

/// The [`LimitClock`] of the machine.
pub(super) fn limit_passes(limit: Duration, ended: &Receiver<()>) -> bool {
    matches!(ended.recv_timeout(limit), Err(RecvTimeoutError::Timeout))
}

/// Runs the builds of a measure.
pub(super) struct Builder<'a> {
    /// Where the measure works.
    pub(super) layout: &'a Layout,
    /// What the measure is asked to do.
    pub(super) options: &'a Options,
    /// The Cargo that runs the builds.
    pub(super) cargo: &'a OsStr,
    /// The clock of the limit of a trial.
    pub(super) limit_clock: LimitClock<'a>,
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
            .env(SPEAKING.0, SPEAKING.1)
            .args([TARGET_DIRECTORY_OPTION, target])
            .args([
                "--config",
                &format!(
                    "{}={}",
                    BUILD_DIRECTORY_KEY.join("."),
                    toml_basic_string(target)
                ),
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
        let file = File::create(&path).map_err(Error::io(action::CREATE, &path))?;
        Ok((path, file))
    }

    /// Runs `command` to its end, its error stream sent to the log of `step`, and returns
    /// how long it ran, with that log. With a `limit`, a command that runs longer is stopped, with what it
    /// started, and gives no figure. The command runs in a tree of its own
    /// (`t3dd_process_transport::TreeHeld`), ended whole when a signal stops the tool.
    ///
    /// The clock is read right before the command starts and right after it ends. The
    /// tool sleeps in between: it reads nothing from the command while it runs, and the
    /// watch of the limit, when there is one, sleeps on its own thread until the limit.
    fn run(&self, step: &str, mut command: Command, limit: Option<Duration>) -> Result<Ran> {
        let (log_path, log) = self.log(step, LOG_EXTENSION)?;
        command.stderr(Stdio::from(log));
        // The launch takes the command: what the errors say of it is kept.
        let mut told = Command::new(command.get_program());
        told.args(command.get_args());
        let start = Instant::now();
        let child = TreeHeld::launch_held(command);
        let limit = limit.map(|longest| (longest, self.limit_clock));
        let tries = Tries {
            attempts: self.options.stop_reads,
            pause: self.options.stop_read_pause,
        };
        let rounds = self.options.stop_rounds;
        #[cfg(unix)]
        let frozen_poll = self.options.frozen_poll;
        #[cfg(unix)]
        let waited = child.and_then(|child| wait_within(child, limit, tries, rounds, frozen_poll));
        #[cfg(not(unix))]
        let waited = child.and_then(|child| wait_within(child, limit, tries, rounds));
        let Waited {
            status,
            stopped,
            ended,
        } = waited.map_err(process::spawn_error(&told))?;
        if stopped {
            return Err(Error::TrialTimedOut {
                build: step.replace('-', " "),
                seconds: limit.map_or(0, |(longest, _)| longest.as_secs()),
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
                &told,
                status,
                FailureOutput::Log {
                    path: log_path,
                    last_lines,
                },
            ));
        }
        let log = fs::read(&log_path).map_err(Error::io(action::READ, &log_path))?;
        Ok(Ran {
            duration: ended.duration_since(start),
            log: String::from_utf8_lossy(&log).into_owned(),
        })
    }

    /// Runs the measured command of the trial `index` in the copy `tree`, under its log, and
    /// returns how long it took and what it compiled; past the longest time of a trial, it is
    /// stopped. A build that waited for another Cargo says so: the wait is in its time.
    pub(super) fn timed_build(&self, index: usize, tree: &Tree) -> Result<Built> {
        let mut command = self.command_in(tree)?;
        command.stdout(Stdio::null());
        let limit = self
            .options
            .trial_timeout
            .map(|seconds| Duration::from_secs(seconds.get()));
        let ran = self.run(&trial_step(index), command, limit)?;
        Ok(Built {
            duration: ran.duration,
            compiled: compiled_packages(&ran.log),
            waited: wait_for_another_cargo(&ran.log),
        })
    }

    /// Runs the measured command, under the log of `step`, without timing it: the packages it
    /// compiled.
    pub(super) fn build(&self, step: &str) -> Result<BTreeSet<String>> {
        let mut command = self.command()?;
        command.stdout(Stdio::null());
        Ok(compiled_packages(&self.run(step, command, None)?.log))
    }

    /// The file of the step `step` with `extension`, among the logs of the measure.
    fn log_path(&self, step: &str, extension: &str) -> PathBuf {
        self.layout
            .path(&self.layout.logs)
            .join(format!("{step}.{extension}"))
    }

    /// Builds without timing, asking Cargo what it produced: the units of the build,
    /// each with its files, and the log of the build, which holds every command of the
    /// compiler. A build that produced nothing is refused: a measure of it would time
    /// nothing.
    pub(super) fn priming_build(&self) -> Result<(Vec<Unit>, String)> {
        let (messages_path, messages) = self.log(PRIMING_STEP, t3dd_base::JSON_EXTENSION_NAME)?;
        let mut command = self.command()?;
        command
            .arg(MESSAGE_FORMAT)
            .arg(VERBOSE)
            .stdout(Stdio::from(messages));
        let log = self.run(PRIMING_STEP, command, None)?.log;
        let text =
            fs::read_to_string(&messages_path).map_err(Error::io(action::READ, &messages_path))?;
        let units = units_of(&text)?;
        if units.is_empty() {
            return Err(unexpected(
                super::PRIMING_BUILD,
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

/// What a build that ended well gives: how long it ran, and its log.
#[derive(Debug)]
struct Ran {
    duration: Duration,
    log: String,
}

/// What a trial gives: how long its build took, the packages it compiled, and its wait for
/// another Cargo.
pub(super) struct Built {
    pub(super) duration: Duration,
    pub(super) compiled: BTreeSet<String>,
    /// The line by which it says it waited for another Cargo, if it did.
    pub(super) waited: Option<String>,
}

/// What starts the line Cargo writes for a package it compiles, or whose build script it runs.
const COMPILING: &str = "Compiling";

/// What starts the line Cargo writes when it waits for a lock another Cargo holds.
const WAITING: &str = "Blocking waiting for file lock";

/// The lines of the log of a build that start with the words `status` of Cargo, the colors of a
/// terminal left out.
fn status_lines<'l>(log: &'l str, status: &'l str) -> impl Iterator<Item = String> + 'l {
    // Only the lines that may be of that status are cleaned of their colors.
    let first_word = status.split_whitespace().next().unwrap_or(status);
    log.lines()
        .filter(move |line| line.contains(first_word))
        .map(|line| without_colors(line).trim_start().to_owned())
        .filter(move |line| line.starts_with(status))
}

/// The packages a build compiled, as its log names them (`Compiling <name> v<version>`).
fn compiled_packages(log: &str) -> BTreeSet<String> {
    status_lines(log, COMPILING)
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            (words.next() == Some(COMPILING))
                .then(|| words.next().map(str::to_owned))
                .flatten()
        })
        .collect()
}

/// The line by which a build says it waited for another Cargo, if it did.
fn wait_for_another_cargo(log: &str) -> Option<String> {
    status_lines(log, WAITING).next()
}

/// `line` without the sequences that color it in a terminal (`ESC [ … m`).
fn without_colors(line: &str) -> String {
    let mut plain = String::with_capacity(line.len());
    let mut characters = line.chars();
    while let Some(character) = characters.next() {
        if character == '\u{1b}' {
            // The sequence ends with its first letter.
            for inside in characters.by_ref() {
                if inside.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            plain.push(character);
        }
    }
    plain
}

/// Reads the processes of the machine now: `bench_runner::ProcessList::read`, or the listings a
/// test gives.
#[cfg(any(unix, windows))]
type ReadProcesses<'a> = &'a mut dyn FnMut() -> std::result::Result<ProcessList, String>;

/// How the stop of a build reads the processes: how many times it tries each reading, and on
/// Windows each launch of `taskkill` (`dev.build_time.stop_reads`), and the pause between two
/// tries (`dev.build_time.stop_read_pause_ms`).
#[derive(Clone, Copy, Debug)]
struct Tries {
    attempts: NonZeroU32,
    pause: Duration,
}

/// Whether `act` succeeded, tried up to `tries.attempts` times, a pause of `tries.pause` between
/// two tries, none after the last.
#[cfg(any(unix, windows))]
fn trying<T>(tries: Tries, act: &mut dyn FnMut() -> Option<T>) -> Option<T> {
    for attempt in 0..tries.attempts.get() {
        if attempt > 0 {
            thread::sleep(tries.pause);
        }
        if let Some(done) = act() {
            return Some(done);
        }
    }
    None
}

/// One reading of the processes by `read`, tried as `tries` says; none when every try failed.
#[cfg(any(unix, windows))]
fn read_trying(tries: Tries, read: ReadProcesses<'_>) -> Option<ProcessList> {
    trying(tries, &mut || read().ok())
}

/// Whether the build was already waited for by the thread that waits for it: from then on it
/// gets no signal.
type RootWaited<'a> = &'a mut dyn FnMut() -> bool;

/// Ends at once every process the system holds in the tree of the build: its group of processes
/// under Unix, its job object on Windows (`t3dd_process_transport::TreeEnder::end_all`).
type EndHeld<'a> = &'a mut dyn FnMut();

/// Sends a signal to each of the processes given, one call to the system each: the numbers it
/// reached. [`signal`], or what a test records.
#[cfg(unix)]
type SendSignal<'a> = &'a mut dyn FnMut(Signal, &[u32]) -> BTreeSet<u32>;

/// Stops the process `id` and every process it started, at any depth (the compilers Cargo
/// runs), one whose parent ended included: it stays in the group of processes the build leads
/// (`t3dd_process_transport::TreeHeld`), by which the list of processes still gives it to the tree
/// (`bench_runner::ProcessList::tree_below`). The process `id` is frozen at once, before anything
/// is read, so that it starts nothing more while the list is read; each process read is frozen in
/// turn, and the tree read again until it holds no new one (a frozen process starts no other),
/// then all are stopped at once. No signal goes to a number
/// the system may have given again to another process (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, `042-arret-d-un-essai-l-heure-de-depart-du-programme.md`).
/// Each reading is tried as `tries` says. `end_held` ends the whole group at once, last.
#[cfg(unix)]
fn stop(
    id: u32,
    tries: Tries,
    _rounds: NonZeroU32,
    root_waited: RootWaited<'_>,
    end_held: EndHeld<'_>,
) {
    stop_tree(
        id,
        tries,
        root_waited,
        &mut ProcessList::read,
        &mut signal,
        end_held,
    );
}

/// [`stop`], reading the processes by `read` and sending each signal by `send`.
///
/// The build `id` gets a signal only while `root_waited` has not said it was waited for (once
/// said, it stays said). Its number is held all along: the tool waits for its end without taking
/// it back ([`wait_within`]). Once its freeze reached it, it gets the end whatever the readings
/// show; a build its freeze did not reach gets the end only when the last reading shows it with
/// the start the first reading gave it. A reading that shows it with another start, or no more,
/// or a build waited for, ends the rounds.
///
/// A new process of the tree is frozen at the reading that shows it when its parent is frozen
/// (or is the build, frozen first): a frozen parent cannot take back the number of its child,
/// which therefore goes to no other process. Another new process is frozen when two readings in
/// a row list it under the same number with the same start, the second made just before the
/// signal: each reading confirms the one before. Each signal goes to one number, by one call to
/// the system: a process counts as frozen exactly when its freeze reached it; one it did not
/// reach (it ended, or is not ours to signal) is never signalled again. The reading that shows
/// nothing new is made after the last freeze, and confirms the frozen just before the end. When
/// no reading can be made any more, the frozen are ended as they are: a frozen process does not
/// end by itself, and its parent, frozen or the build, cannot take back its number.
///
/// Once the stop has begun, its group gets the end too, by `end_held`, even when the build ended by
/// itself meanwhile: what no reading showed, or no freeze reached, ends with it. The number of the
/// group is that of the build, which is not taken back before the stop ends; a group no longer
/// held gets nothing (`t3dd_process_transport::TreeEnder::end_all`).
#[cfg(unix)]
fn stop_tree(
    id: u32,
    tries: Tries,
    root_waited: RootWaited<'_>,
    read: ReadProcesses<'_>,
    send: SendSignal<'_>,
    end_held: EndHeld<'_>,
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
    let root_frozen = send(FREEZE_SIGNAL, &[id]).contains(&id);
    // The numbers the freeze reached, the build first when it did: only they hold the numbers of
    // their children.
    let mut frozen_numbers: BTreeSet<u32> = root_frozen.then_some(id).into_iter().collect();
    let mut frozen = BTreeSet::new();
    // The processes a freeze did not reach: never signalled again.
    let mut unreached = BTreeSet::new();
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
        let mut to_freeze: BTreeSet<ProcessStart> = now
            .born_of(&frozen_numbers)
            .into_iter()
            .filter(|p| new.contains(p))
            .collect();
        if let Some(before) = &before {
            to_freeze.extend(before.still_as_seen(&new));
        }
        if !to_freeze.is_empty() {
            let numbers: Vec<u32> = to_freeze.iter().map(|p| p.pid).collect();
            let reached = send(FREEZE_SIGNAL, &numbers);
            for process in to_freeze {
                if reached.contains(&process.pid) {
                    frozen_numbers.insert(process.pid);
                    frozen.insert(process);
                } else {
                    unreached.insert(process);
                }
            }
        }
        before = Some(now);
    };
    let end_root = !waited()
        && (root_frozen
            || match (&last, &root_start) {
                // No reading made: nothing says the build is another process.
                (None, _) => true,
                (Some(now), Some(start)) => now
                    .still_as_seen(&BTreeSet::from([start.clone()]))
                    .contains(start),
                (Some(_), None) => false,
            });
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
        // A number not reached has ended: nothing more to do.
        send(STOP_SIGNAL, &numbers);
    }
    // Even when the build ended by itself meanwhile: what it left in its group ends too.
    end_held();
}

/// The signal that freezes a process, which it cannot ignore.
#[cfg(unix)]
const FREEZE_SIGNAL: Signal = Signal::STOP;

/// The signal that ends a process, frozen or not, which it cannot ignore.
#[cfg(unix)]
const STOP_SIGNAL: Signal = Signal::KILL;

/// Sends `signal` to each of the processes `ids`, by one call to the system each
/// (`rustix::process::kill_process`, `kill(2)`): the numbers it reached. A number it did not
/// reach is a process that ended (`ESRCH`), one not ours to signal (`EPERM`), or no number of a
/// process.
#[cfg(unix)]
fn signal(signal: Signal, ids: &[u32]) -> BTreeSet<u32> {
    ids.iter()
        .copied()
        .filter(|&id| {
            i32::try_from(id)
                .ok()
                .and_then(rustix::process::Pid::from_raw)
                .is_some_and(|pid| rustix::process::kill_process(pid, signal).is_ok())
        })
        .collect()
}

/// Stops the process `id` and the processes it started. Windows has no signal that freezes a
/// process: the tree is ended in rounds ([`end_tree_in_rounds`]) by `taskkill`. The process `id`
/// is always ended: the tool holds it open, and Windows gives no other process the number of a
/// process held open; whether it was waited for changes nothing. `end_held` then ends the job
/// object of the build, which holds a process whose parent ended too.
#[cfg(windows)]
fn stop(
    id: u32,
    tries: Tries,
    rounds: NonZeroU32,
    _root_waited: RootWaited<'_>,
    end_held: EndHeld<'_>,
) {
    end_tree_in_rounds(id, rounds, tries, &mut ProcessList::read, &mut |numbers| {
        // Launched: a process it could not stop has ended, and its build is over.
        Command::new("taskkill")
            .arg("/F")
            .args(
                numbers
                    .iter()
                    .flat_map(|pid| ["/PID".to_owned(), pid.to_string()]),
            )
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
    });
    end_held();
}

/// Ends the process `id`, held open, and what descends from it, in rounds, by `end`, which says
/// whether the end could be launched, launched again as `tries` says. At each round, one reading
/// (tried as `tries` says); the first round ends the process `id` and the descendants it shows;
/// each later round ends the new descendants it shows, until a reading shows none, at most
/// `rounds` rounds (`dev.build_time.stop_rounds`). A reading that cannot be made at the first
/// round ends the process `id` alone and the rounds; at a later round, it ends the rounds. An end
/// that cannot be launched ends the rounds: its processes are not counted as ended.
///
/// A descendant is a child of the process `id`, whose number the tool holds, created after it
/// (its start read at the first round), or of a process already ended, at any depth
/// (`bench_runner::ProcessList::descendants_of`). The end of a process is bounded by the time of
/// the reading that follows it (`ProcessList::read_at`, the clock of the listing itself): a child
/// of an ended process is one created after it and no later than that time. What a process
/// started between a reading and its end is ended at the next round.
#[cfg(any(windows, test))]
fn end_tree_in_rounds(
    id: u32,
    rounds: NonZeroU32,
    tries: Tries,
    read: ReadProcesses<'_>,
    end: &mut dyn FnMut(&[u32]) -> bool,
) {
    let mut ended: Vec<EndedProcess> = Vec::new();
    // The processes ended at the round before: the reading that follows bounds their end.
    let mut ending: Vec<ProcessStart> = Vec::new();
    let mut root_start: Option<ProcessStart> = None;
    for round in 0..rounds.get() {
        let Some(now) = read_trying(tries, read) else {
            if round == 0 {
                trying(tries, &mut || end(&[id]).then_some(()));
            }
            return;
        };
        // A reading that does not give its time gives no bound: 0, earlier than any creation, so
        // that no child of these processes is taken.
        let ended_by = now.read_at().unwrap_or(0);
        ended.extend(
            ending
                .drain(..)
                .map(|start| EndedProcess { start, ended_by }),
        );
        if round == 0 {
            root_start = now.start_of(id);
        }
        let new = now.descendants_of(id, root_start.as_ref(), &ended);
        let numbers: Vec<u32> = (round == 0)
            .then_some(id)
            .into_iter()
            .chain(new.iter().map(|p| p.pid))
            .collect();
        if numbers.is_empty() || trying(tries, &mut || end(&numbers).then_some(())).is_none() {
            return;
        }
        ending.extend(new);
    }
}

/// No tool stops a process from outside on this system: the limit is not kept.
#[cfg(not(any(unix, windows)))]
fn stop(
    _id: u32,
    _tries: Tries,
    _rounds: NonZeroU32,
    _root_waited: RootWaited<'_>,
    _end_held: EndHeld<'_>,
) {
}

/// Waits for `build` to end; with a `limit`, its longest time and the clock that says when it is
/// past, stops it once it is, each reading of the processes tried as `tries` says, in `rounds`
/// rounds at most on Windows. Gives its status, whether it was stopped, and when it ended, read
/// before the watch of the limit is joined.
///
/// Under Unix, the end of the build is waited for without taking it back by the one wait of the
/// repository (`t3dd_process_transport::TreeHeld::wait_unreaped`), which on macOS, where the system
/// answers for a frozen child too, looks again after `frozen_poll` (`dev.build_time.frozen_poll_ms`)
/// while the stop holds the build frozen; then the thread that stops it is told, it is joined, and
/// only then is the build taken back: its number, and that of its group, are its own during the
/// whole stop, and as long as a signal that stops the tool is passed on to the group. When the
/// system cannot wait so, the build is taken back first, as on Windows, where the tool holds the
/// build open and its number is its own anyway.
fn wait_within(
    mut build: TreeHeld,
    limit: Option<(Duration, LimitClock<'_>)>,
    tries: Tries,
    rounds: NonZeroU32,
    #[cfg(unix)] frozen_poll: Duration,
) -> io::Result<Waited> {
    let id = build.id();
    let (ended, ending) = mpsc::channel::<()>();
    thread::scope(|scope| {
        let watch = limit.map(|(longest, passes)| {
            let tree = build.ender();
            scope.spawn(move || {
                if !passes(longest, &ending) {
                    return false;
                }
                // Waited for once the waiting thread said so, or once it is gone.
                let mut waited = || !matches!(ending.try_recv(), Err(TryRecvError::Empty));
                stop(id, tries, rounds, &mut waited, &mut || {
                    // A group or a job no longer held has nothing left to end.
                    let _ended = tree.end_all();
                });
                true
            })
        });
        #[cfg(unix)]
        let held = build.wait_unreaped(frozen_poll).is_ok();
        #[cfg(not(unix))]
        let held = false;
        let taken_back_first = (!held).then(|| build.take_back());
        let ended_at = Instant::now();
        // The watch is told the build ended; it may have stopped it just before. Without a watch,
        // no one listens.
        let _ = ended.send(());
        let stopped = watch.is_some_and(|watch| watch.join().unwrap_or(false));
        let status = match taken_back_first {
            Some(status) => status,
            None => build.take_back(),
        };
        status.map(|status| Waited {
            stopped: ended_by_its_stop(stopped, status),
            status,
            ended: ended_at,
        })
    })
}

/// How a build ended.
struct Waited {
    status: ExitStatus,
    /// Whether the limit of its time ended it.
    stopped: bool,
    /// When its end was seen.
    ended: Instant,
}

/// Whether a build that ended with `status` was ended by the stop `asked`: a build that ended
/// well had done its work before the stop reached it, at the very limit of its time.
fn ended_by_its_stop(asked: bool, status: ExitStatus) -> bool {
    asked && !status.success()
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

/// The package of a unit of one file ([`unit_of_file`]).
#[cfg(test)]
pub(super) const PACKAGE_OF_A_FILE: &str = "package";

/// A unit of one file, for the tests of what a trial compiled.
#[cfg(test)]
pub(super) fn unit_of_file(file: PathBuf) -> Unit {
    Unit {
        label: file.to_string_lossy().into_owned(),
        package: PACKAGE_OF_A_FILE.to_owned(),
        manifest: PathBuf::new(),
        build_script: false,
        files: vec![file],
    }
}

/// What every message of Cargo holds at its start, and no other line.
const MESSAGE_START: &str = "{\"reason\":";

/// Reads the units of a build from the messages Cargo printed, one JSON document a line. Cargo
/// gives what the compiler prints as it is, between its messages (a procedural macro that
/// writes on its output): such a line is not a message.
fn units_of(messages: &str) -> Result<Vec<Unit>> {
    let mut units = Vec::new();
    for line in messages.lines().filter(|line| line.contains(MESSAGE_START)) {
        let message = MESSAGES.parse(line)?;
        let Some(Artifact {
            manifest,
            package_id: package,
            target: name,
            kinds,
            files,
            test,
            executable: _,
        }) = artifact_of(&message)?
        else {
            continue;
        };
        let manifest = PathBuf::from(manifest);
        let files = files.into_iter().map(PathBuf::from).collect();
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
    let resolved_snapshot =
        fs::canonicalize(snapshot).map_err(Error::io(action::RESOLVE, snapshot))?;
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

/// Watches the files of the units of a build, to tell, with the packages the build says it
/// compiled, what each later build compiled.
///
/// A build that compiles a unit writes its files again, and names its package in its log.
/// Reading both after the build costs the build nothing, and relies on nothing of how Cargo
/// arranges its build directory. Each tells what the other cannot:
///
/// - the files tell the units of a package apart, which the log does not;
/// - the log tells a file Cargo only copied again, where the file system has no hard link,
///   from one it compiled;
/// - a package the log names without any file of it written again did work the files do not
///   show: a build script that ran again, its library left as it was, or a unit compiled again
///   to files of the same size within the resolution of the file times. All its units count.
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

    /// Looks again: what was written until now is no work of the next build.
    pub(super) fn look_again(&mut self) {
        self.stamps = Self::look(self.units);
    }

    /// Looks again, after a build that says it compiled the packages `compiled`, and returns
    /// the indices of the units it compiled since the last look.
    pub(super) fn rebuilt_since_last_look(
        &mut self,
        compiled: &BTreeSet<String>,
    ) -> BTreeSet<usize> {
        let stamps = Self::look(self.units);
        let rewritten: BTreeSet<usize> = self
            .stamps
            .iter()
            .zip(&stamps)
            .zip(self.units)
            .enumerate()
            .filter(|(_, ((before, after), unit))| {
                before != after && compiled.contains(&unit.package)
            })
            .map(|(index, _)| index)
            .collect();
        self.stamps = stamps;
        let shown: BTreeSet<&str> = rewritten
            .iter()
            .filter_map(|&index| self.units.get(index))
            .map(|unit| unit.package.as_str())
            .collect();
        self.units
            .iter()
            .enumerate()
            .filter(|(index, unit)| {
                rewritten.contains(index)
                    || (compiled.contains(&unit.package) && !shown.contains(unit.package.as_str()))
            })
            .map(|(index, _)| index)
            .collect()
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
    #[cfg(unix)]
    use crate::test_support;
    use crate::test_support::TemporaryDirectory;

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

    /// A signal sent, as the tests record it: the signal, and the numbers it went to.
    #[cfg(unix)]
    type SentSignal = (Signal, Vec<u32>);

    /// [`stop_with`], every signal reaching its processes, the build never waited for.
    #[cfg(unix)]
    fn stop_of(listings: &[Option<&str>]) -> (Vec<SentSignal>, usize) {
        stop_with(listings, None, usize::MAX)
    }

    /// [`stop_as`], every signal reaching each of its numbers but `refused`, as a process that
    /// ended or is not ours to signal.
    #[cfg(unix)]
    fn stop_with(
        listings: &[Option<&str>],
        refused: Option<u32>,
        waited_at: usize,
    ) -> (Vec<SentSignal>, usize) {
        stop_as(listings, waited_at, &mut |_, ids| {
            ids.iter()
                .copied()
                .filter(|&id| Some(id) != refused)
                .collect()
        })
    }

    /// The signals [`stop_tree`] sends when it reads `listings` ([`Readings`]), for the build
    /// numbered 10, each reading tried [`tries`] times, each signal reaching the numbers `answer`
    /// says; and how many readings it made. The waiting thread says once, at the look numbered
    /// `waited_at` (counted from 0), that the build was waited for, as a message read once.
    #[cfg(unix)]
    fn stop_as(
        listings: &[Option<&str>],
        waited_at: usize,
        answer: &mut dyn FnMut(Signal, &[u32]) -> BTreeSet<u32>,
    ) -> (Vec<SentSignal>, usize) {
        let mut readings = Readings::of(listings);
        let mut looks = 0;
        let mut signals = Vec::new();
        let mut group_ends = 0;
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
                signals.push((signal, ids.to_vec()));
                answer(signal, ids)
            },
            &mut || group_ends += 1,
        );
        // The group ends once the stop has begun, the build ended by itself meanwhile included:
        // its number stays the build's until the watch is joined.
        assert_eq!(group_ends, usize::from(waited_at > 0));
        (signals, readings.count)
    }

    /// The signals of [`stop_of`].
    #[cfg(unix)]
    fn signals_of_a_stop(listings: &[Option<&str>]) -> Vec<SentSignal> {
        stop_of(listings).0
    }

    /// `signal` sent to `ids`, as [`stop_of`] records it.
    #[cfg(unix)]
    fn sent(signal: Signal, ids: &[u32]) -> SentSignal {
        (signal, ids.to_vec())
    }

    /// The build 10 and its compiler 42 frozen one after the other, then both ended.
    #[cfg(unix)]
    fn frozen_then_stopped() -> [SentSignal; 3] {
        [
            sent(FREEZE_SIGNAL, &[10]),
            sent(FREEZE_SIGNAL, &[42]),
            sent(STOP_SIGNAL, &[10, 42]),
        ]
    }

    /// The build 10, and its compiler 42, as one reading lists them.
    #[cfg(unix)]
    const BUILD_AND_COMPILER: &str = "10 1 10 Sat Dec  5 13:40:01 2026\n\
                                      42 10 10 Sat Dec  5 13:40:01 2026\n";

    /// The build 10, and the number 42 given again to another program, started later, which the
    /// build did not start.
    #[cfg(unix)]
    const NUMBER_GIVEN_AGAIN: &str = "10 1 10 Sat Dec  5 13:40:01 2026\n\
                                      42 1 42 Sat Dec  5 13:40:07 2026\n";

    /// The build 10, its compiler 42, and the compiler's child 43.
    #[cfg(unix)]
    const BUILD_AND_GRANDCHILD: &str = "10 1 10 Sat Dec  5 13:40:01 2026\n\
                                        42 10 10 Sat Dec  5 13:40:01 2026\n\
                                        43 42 10 Sat Dec  5 13:40:01 2026\n";

    /// [`BUILD_AND_GRANDCHILD`], 43 ended and its number given to another program, started later.
    #[cfg(unix)]
    const GRANDCHILD_NUMBER_GIVEN_AGAIN: &str = "10 1 10 Sat Dec  5 13:40:01 2026\n\
                                                 42 10 10 Sat Dec  5 13:40:01 2026\n\
                                                 43 1 43 Sat Dec  5 13:40:09 2026\n";

    /// Four generations: the build 10, 42, 43 and 44, each the child of the one before.
    #[cfg(unix)]
    const FOUR_GENERATIONS: &str = "10 1 10 Sat Dec  5 13:40:01 2026\n\
                                    42 10 10 Sat Dec  5 13:40:01 2026\n\
                                    43 42 10 Sat Dec  5 13:40:01 2026\n\
                                    44 43 10 Sat Dec  5 13:40:01 2026\n";

    /// The build 10, and two children of it, 42 and 44.
    #[cfg(unix)]
    const BUILD_AND_TWO_COMPILERS: &str = "10 1 10 Sat Dec  5 13:40:01 2026\n\
                                           42 10 10 Sat Dec  5 13:40:01 2026\n\
                                           44 10 10 Sat Dec  5 13:40:01 2026\n";

    /// The build 10 shown with another start, its number given again, and 42 as before.
    #[cfg(unix)]
    const BUILD_GIVEN_AGAIN: &str = "10 1 10 Sat Dec  5 13:40:09 2026\n\
                                     42 10 10 Sat Dec  5 13:40:01 2026\n";

    #[test]
    #[cfg(unix)]
    fn a_child_of_a_frozen_process_is_frozen_at_the_reading_that_shows_it() {
        let (signals, readings) = stop_of(&[Some(BUILD_AND_COMPILER)]);
        assert_eq!(signals, frozen_then_stopped());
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
        assert_eq!(signals, frozen_then_stopped());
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
        assert_eq!(signals, frozen_then_stopped());
        assert_eq!(readings, 4);
    }

    #[test]
    #[cfg(unix)]
    fn the_frozen_are_ended_when_no_reading_can_be_made() {
        let (signals, readings) = stop_of(&[Some(BUILD_AND_COMPILER), None]);
        assert_eq!(signals, frozen_then_stopped());
        assert_eq!(readings, 1 + TRIES.get() as usize);
    }

    #[test]
    #[cfg(unix)]
    fn a_child_of_a_freeze_that_failed_waits_for_its_confirmation() {
        // The freeze of 42 does not reach it: 42 is not frozen, never signalled again, and gets
        // no end; its child 43, first seen at the second reading, is not held by it, and is
        // frozen only once the third reading confirms it.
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

    #[test]
    #[cfg(unix)]
    fn each_number_is_frozen_on_its_own() {
        // One freeze for 42 and 44 does not reach 42: 44, reached, is frozen and ended; 42 is
        // left alone.
        let (signals, _) = stop_with(&[Some(BUILD_AND_TWO_COMPILERS)], Some(42), usize::MAX);
        assert_eq!(
            signals,
            [
                sent(FREEZE_SIGNAL, &[10]),
                sent(FREEZE_SIGNAL, &[42, 44]),
                sent(STOP_SIGNAL, &[10, 44]),
            ]
        );
    }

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
        // The third look sees the build waited for, once: the rounds end, and the frozen 42,
        // confirmed by the last reading, alone gets the end.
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
    fn a_frozen_build_gets_its_end_whatever_the_readings_show() {
        // Its number is held: a reading that shows it with another start ends the rounds, and
        // the build, frozen, gets its end all the same.
        let (signals, _) = stop_of(&[Some(BUILD_AND_COMPILER), Some(BUILD_GIVEN_AGAIN)]);
        assert_eq!(signals, frozen_then_stopped());
    }

    #[test]
    #[cfg(unix)]
    fn a_build_not_frozen_and_shown_with_another_start_gets_no_end() {
        let (signals, _) = stop_with(
            &[Some(BUILD_AND_COMPILER), Some(BUILD_GIVEN_AGAIN)],
            Some(10),
            usize::MAX,
        );
        assert_eq!(signals, [sent(FREEZE_SIGNAL, &[10])]);
    }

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

    /// The ends [`end_tree_in_rounds`] sends for the build 10 when it reads `listings`
    /// ([`Readings::of_windows`]), `taskkill` launched each time.
    fn rounds_of(listings: &[Option<&str>]) -> Vec<Vec<u32>> {
        rounds_launching(listings, 0)
    }

    /// [`rounds_of`], the first `not_launched` launches of `taskkill` failing; every launch,
    /// failed or not, recorded.
    fn rounds_launching(listings: &[Option<&str>], not_launched: usize) -> Vec<Vec<u32>> {
        let mut readings = Readings::of_windows(listings);
        let mut ends = Vec::new();
        end_tree_in_rounds(
            10,
            ROUNDS,
            tries(),
            &mut || readings.read(),
            &mut |numbers| {
                ends.push(numbers.to_vec());
                ends.len() > not_launched
            },
        );
        ends
    }

    /// The build 10, created at 100, and its compiler 42, created at 150, read at 160, as
    /// PowerShell lists them: the time of the reading first.
    const WINDOWS_BUILD_AND_COMPILER: &str = "160\n10 4 100\n42 10 150\n";

    #[test]
    fn what_a_tree_starts_before_its_end_is_ended_at_the_next_round() {
        // 43, created by 42 at 180, between the first reading and the end of 42, is ended at the
        // second round, read at 300; the third reading shows nothing new.
        let compiler_left_a_child = "300\n43 42 180\n";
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
        assert_eq!(
            rounds_of(&[None, None, None, Some("300\n44 10 200\n")]),
            [vec![10]]
        );
    }

    #[test]
    fn a_child_of_a_number_given_again_is_not_of_the_tree() {
        // 42 ended, its number given to another program created at 300, listed, whose child 99
        // was created at 350, after it: no parent of the tree.
        assert_eq!(
            rounds_of(&[
                Some(WINDOWS_BUILD_AND_COMPILER),
                Some("400\n42 7 300\n99 42 350\n")
            ]),
            [vec![10, 42]]
        );
        // A child created before its parent is not its child either.
        assert_eq!(
            rounds_of(&[Some(WINDOWS_BUILD_AND_COMPILER), Some("400\n98 42 120\n")]),
            [vec![10, 42]]
        );
        // Nor a child of the build created before the build.
        assert_eq!(
            rounds_of(&[Some("160\n10 4 100\n41 10 90\n42 10 150\n")]),
            [vec![10, 42]]
        );
    }

    #[test]
    fn a_child_of_an_ended_parent_is_judged_by_the_parent_the_system_wrote() {
        // 42 ended; its number went to a program created at 300; 43, a child of the first 42
        // created at 200, before that program, is listed under the parent 42, which the reading
        // unlinks (a listed parent created after its child): it is of the tree all the same.
        assert_eq!(
            rounds_of(&[
                Some(WINDOWS_BUILD_AND_COMPILER),
                Some("400\n42 7 300\n43 42 200\n"),
            ]),
            [vec![10, 42], vec![43]]
        );
    }

    #[test]
    fn the_rounds_stop_at_their_bound() {
        // A tree that starts a new child at every round, each created after the reading before
        // and before the reading that follows: five rounds, no more.
        let listings: Vec<String> = (0..8_u32)
            .map(|round| {
                let parent = if round == 0 { 10 } else { 40 + round };
                format!(
                    "{}\n{} {parent} {}\n",
                    200 * round + 160,
                    41 + round,
                    200 * round + 150
                )
            })
            .collect();
        let listings: Vec<Option<&str>> = listings.iter().map(|l| Some(l.as_str())).collect();
        assert_eq!(rounds_of(&listings).len(), ROUNDS.get() as usize);
    }

    #[test]
    fn a_taskkill_that_could_not_be_launched_is_launched_again() {
        // Launched again once, the end of the first round counts: 43 is ended at the second.
        let compiler_left_a_child = "300\n43 42 180\n";
        assert_eq!(
            rounds_launching(
                &[
                    Some(WINDOWS_BUILD_AND_COMPILER),
                    Some(compiler_left_a_child)
                ],
                1
            ),
            [vec![10, 42], vec![10, 42], vec![43]]
        );
        // Never launched: tried as the tries say, then the rounds end, nothing counted as ended.
        assert_eq!(
            rounds_launching(
                &[
                    Some(WINDOWS_BUILD_AND_COMPILER),
                    Some(compiler_left_a_child)
                ],
                usize::MAX
            ),
            vec![vec![10, 42]; TRIES.get() as usize]
        );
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

    /// What `run` gives with a builder of the workspace of the tests, its directory of logs
    /// made, for a test that runs commands through it, the limit of a build told by `limit_clock`.
    fn builder_in<T>(
        directory: &TemporaryDirectory,
        options: &Options,
        limit_clock: LimitClock<'_>,
        run: impl FnOnce(&Builder<'_>) -> T,
    ) -> Result<T> {
        let workspace = crate::build_time::fixture::described(directory)?;
        let layout = Layout::locate(&workspace, directory.path(), options)?;
        layout.claim()?;
        let builder = Builder {
            layout: &layout,
            options,
            cargo: OsStr::new(process::CARGO_PROGRAM),
            limit_clock,
        };
        Ok(run(&builder))
    }

    /// A build that starts a process of its own and outlives its limit, run as the measure
    /// runs a timed build: it leads a group of its own, and stopping it at the limit stops what it
    /// started, a process whose parent ended before included
    /// (`t3dd_process_transport` tests that a stop of the tool ends that group). Faults seen
    /// failing: the orphan left out of the tree by its parent; the build in the group of the tool.
    ///
    /// No speed of the machine changes it: the clock of the limit is the test's, and passes once
    /// the stand-in has said its group, the orphan and its child
    /// (`test_support::limit_past_once_there`); the end of a process is waited for until it is
    /// gone, a condition (M. Fowler, « Eradicating Non-Determinism in Tests »,
    /// martinfowler.com/articles/nonDeterminism.html).
    #[test]
    #[cfg(unix)]
    fn a_build_past_its_limit_is_stopped_with_what_it_started() -> Result<()> {
        let directory = TemporaryDirectory::create("stop-tree");
        let group_file = directory.path().join("group");
        let child_file = directory.path().join("child");
        let child_part = directory.path().join("child.part");
        let orphan_file = directory.path().join("orphan");
        let orphan_part = directory.path().join("orphan.part");
        let mut child = test_support::StopsWhenDropped(vec![child_file.clone(), child_part]);
        let mut orphan = test_support::StopsWhenDropped(vec![orphan_file.clone(), orphan_part]);
        let options = crate::build_time::fixture::options(crate::build_time::Measure::Cold)?;
        // The child is the last thing the stand-in says.
        let clock = |_: Duration, ended: &Receiver<()>| {
            test_support::limit_past_once_there(&child_file, ended)
        };
        let outcome = builder_in(&directory, &options, &clock, |builder| {
            // A stand-in for Cargo: says its group; a shell of its own starts a process that
            // sleeps long, says its number and ends, which leaves that process no parent of the
            // tree; then it starts a child as long, says its number, and waits. Each file is
            // written whole, then renamed: one there is one said entirely.
            let mut command = Command::new("sh");
            command
                .arg("-c")
                .arg(format!(
                    "ps -o pgid= -p $$ > \"$1.part\"; mv \"$1.part\" \"$1\"; \
                     (sleep {seconds} & echo $! > \"$3.part\"; mv \"$3.part\" \"$3\"); \
                     sleep {seconds} & echo $! > \"$2.part\"; mv \"$2.part\" \"$2\"; wait",
                    seconds = test_support::LEFT_RUNNING_SECONDS
                ))
                .arg("stand-in")
                .arg(&group_file)
                .arg(&child_file)
                .arg(&orphan_file)
                .stdin(Stdio::null());
            builder.run("trial-1", command, Some(Duration::ZERO))
        })?;
        assert!(
            matches!(outcome, Err(Error::TrialTimedOut { .. })),
            "{outcome:?}"
        );
        // What it started, stopped with it, is gone; then its number, maybe another's already, is
        // not stopped.
        if let Err(still) = child.waits_gone(test_support::LEFT_RUNNING_END_WAIT) {
            panic!("the child of the stand-in ({still}) still runs");
        }
        if let Err(still) = orphan.waits_gone(test_support::LEFT_RUNNING_END_WAIT) {
            panic!("the process whose parent ended ({still}) still runs");
        }
        // In a group of its own: the end of the group never reaches the tool.
        let group =
            fs::read_to_string(&group_file).map_err(Error::io(action::READ, &group_file))?;
        assert_ne!(Some(group.trim().to_owned()), group_of(std::process::id()));
        Ok(())
    }

    /// The clock of the machine: the limit passes, never before its time, while the build runs;
    /// it does not when the build ends first, said or gone, however far the limit is.
    #[test]
    fn the_limit_passes_only_while_the_build_runs() {
        let (ended, ending) = mpsc::channel();
        let limit = Duration::from_millis(1);
        let started = Instant::now();
        assert!(limit_passes(limit, &ending));
        assert!(started.elapsed() >= limit);
        assert_eq!(ended.send(()), Ok(()));
        assert!(!limit_passes(Duration::MAX, &ending));
        drop(ended);
        assert!(!limit_passes(Duration::MAX, &ending));
    }

    /// The wait for the end of a timed build without taking it back is the one of the repository,
    /// written once in `t3dd_process_transport` (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md): no
    /// source of the tool calls the wait of the system itself.
    #[test]
    fn the_wait_without_taking_back_is_the_shared_one() -> Result<()> {
        // The names of the waits of the system, each made of two parts: this test does not find
        // itself. A comment that names one is not a call.
        let system_waits = [
            ["wait", "id"].concat(),
            ["wait", "pid"].concat(),
            ["process::", "wait"].concat(),
        ];
        let shared_wait = [".wait_", "unreaped("].concat();
        let tool = Path::new(env!("CARGO_MANIFEST_DIR"));
        let builder = tool.join("src").join("build_time").join("builder.rs");
        let mut writing_it = Vec::new();
        let mut builder_calls_it = false;
        for folder in ["src", "tests"] {
            for file in crate::math_api::rust_files(&tool.join(folder))? {
                let text = fs::read_to_string(&file).map_err(Error::io(action::READ, &file))?;
                let code = || {
                    text.lines().filter(|line| {
                        !line
                            .trim_start()
                            .starts_with(crate::rust_text::LINE_COMMENT)
                    })
                };
                if code().any(|line| system_waits.iter().any(|wait| line.contains(wait.as_str()))) {
                    writing_it.push(file.clone());
                }
                if file == builder {
                    builder_calls_it = code().any(|line| line.contains(&shared_wait));
                }
            }
        }
        assert!(writing_it.is_empty(), "{writing_it:?}");
        assert!(
            builder_calls_it,
            "the build is no longer waited for by the shared wait"
        );
        Ok(())
    }

    /// The measured command, written to be run again: a path under the system's temporary
    /// folder through its variable, as the command that replays the measure writes it.
    #[test]
    fn the_measured_command_writes_the_temporary_folder_by_its_variable() -> Result<()> {
        let directory = TemporaryDirectory::create("measured-command");
        let elsewhere = TemporaryDirectory::create("measured-command-builds");
        let mut options = crate::build_time::fixture::options(crate::build_time::Measure::Cold)?;
        options.build_directory = Some(elsewhere.path().join("b"));
        let line = builder_in(&directory, &options, &limit_passes, |builder| {
            builder.command_line(None)
        })??;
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
        // A line the compiler prints between two messages is none.
        assert_eq!(
            units_of(&format!("printed by a macro\n{{}}\n{MESSAGES_TEXT}"))?.len(),
            2
        );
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
        assert!(matches!(
            units_of(r#"{"reason":"compiler-artifact""#),
            Err(Error::Json { .. })
        ));
        // What a macro prints before a message, on its line, is no message Cargo writes.
        assert!(matches!(
            units_of(r#"printed {"reason":"build-finished","success":true}"#),
            Err(Error::Json { .. })
        ));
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
    fn reads_the_packages_a_build_compiled_from_its_log() {
        let log = "   Compiling base v0.0.0 (/w/crates/base)\n\
                   \u{1b}[1m\u{1b}[32m   Compiling\u{1b}[0m leaf v0.0.0 (/w/crates/leaf)\n\
                   warning: Compiling is a word\n\
                       Finished `dev` profile in 0.5s\n";
        assert_eq!(
            compiled_packages(log),
            BTreeSet::from(["base".to_owned(), "leaf".to_owned()])
        );
    }

    #[test]
    fn tells_a_build_that_waited_for_another_cargo() {
        let waited = "\u{1b}[1m    Blocking\u{1b}[0m waiting for file lock on package cache\n\
                      Compiling base v0.0.0 (/w/crates/base)\n";
        assert_eq!(
            wait_for_another_cargo(waited).as_deref(),
            Some("Blocking waiting for file lock on package cache")
        );
        for alone in [
            "Compiling base v0.0.0\n",
            "warning: Blocking waiting for file lock\n",
            "",
        ] {
            assert_eq!(wait_for_another_cargo(alone), None, "{alone}");
        }
    }

    /// The measured build speaks whatever the configuration of Cargo asks: the measure reads
    /// what it says.
    #[test]
    fn a_configuration_that_silences_cargo_does_not_silence_the_measure() -> Result<()> {
        let directory = TemporaryDirectory::create("speaking");
        let options = crate::build_time::fixture::options(crate::build_time::Measure::Cold)?;
        let set = builder_in(&directory, &options, &limit_passes, |builder| {
            builder.command().map(|command| {
                command
                    .get_envs()
                    .any(|(name, value)| name == SPEAKING.0 && value == Some(OsStr::new("false")))
            })
        })??;
        assert!(set);
        Ok(())
    }

    /// A build that ended well at the limit of its time is not said stopped.
    #[cfg(unix)]
    #[test]
    fn a_build_that_ended_well_was_not_stopped() {
        use std::os::unix::process::ExitStatusExt as _;
        let killed = ExitStatus::from_raw(9);
        assert!(!ended_by_its_stop(true, ExitStatus::default()));
        assert!(ended_by_its_stop(true, killed));
        assert!(!ended_by_its_stop(false, killed));
    }

    #[test]
    fn reads_the_last_lines_of_a_log_from_its_end() -> Result<()> {
        let directory = TemporaryDirectory::create("last-lines");
        let lines: Vec<String> = (0..5_000).map(|line| format!("line {line}")).collect();
        directory.write("log", &format!("{}\n", lines.join("\n")));
        let path = directory.path().join("log");
        let settings = crate::settings::BuildTimeSettings::default();
        let shown = settings.shown_log_lines();
        let chunk = settings.log_chunk()?;
        let read = |count| last_lines(&path, count, chunk).map_err(Error::io(action::READ, &path));
        assert_eq!(read(2)?, "line 4998\nline 4999");
        assert_eq!(read(1)?, "line 4999");
        directory.write("log", "only\n");
        assert_eq!(read(shown)?, "only");
        // No line break at the end.
        directory.write("log", "first\nsecond");
        assert_eq!(read(1)?, "second");
        // A character of two bytes across the boundary of two pieces read.
        let piece = usize::try_from(chunk.get()).unwrap_or_default();
        let before = "x".repeat(piece);
        directory.write("log", &format!("{before}\né{}\n", "y".repeat(piece - 2)));
        assert_eq!(read(1)?, format!("é{}", "y".repeat(piece - 2)));
        directory.write("log", "");
        assert_eq!(read(shown)?, "");
        Ok(())
    }

    #[test]
    fn finds_the_member_of_each_unit() -> Result<()> {
        let directory = TemporaryDirectory::create("members-of-units");
        // Two members whose manifests end alike, `core` and `x/core`, their copies, and a
        // manifest of neither.
        for manifest in [
            "root/core/Cargo.toml",
            "root/x/core/Cargo.toml",
            "snap/core/Cargo.toml",
            "snap/x/core/Cargo.toml",
            "elsewhere/core/Cargo.toml",
        ] {
            directory.write(manifest, "");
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
            root.join(crate::workspace::DEFAULT_BUILD_FOLDER),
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
            std::os::unix::fs::symlink(&snapshot, &link).map_err(Error::io(action::LINK, &link))?;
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
        let directory = TemporaryDirectory::create("watch");
        directory.write("first.rlib", "one");
        directory.write("second.rlib", "one");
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
        let none = BTreeSet::new();
        let both: BTreeSet<String> = ["first".to_owned(), "second".to_owned()].into();
        let second: BTreeSet<String> = ["second".to_owned()].into();
        assert!(watch.rebuilt_since_last_look(&none).is_empty());

        // A file written again, with another size: its unit was rebuilt.
        directory.write("second.rlib", "one more");
        let rebuilt = watch.rebuilt_since_last_look(&second);
        assert_eq!(watch.labels(&rebuilt), ["second"]);
        assert!(watch.rebuilt_since_last_look(&none).is_empty());

        // A file that appears counts too; labels come out sorted.
        directory.write("first.rmeta", "new");
        directory.write("second.rlib", "again, longer");
        let rebuilt = watch.rebuilt_since_last_look(&both);
        assert_eq!(watch.labels(&rebuilt), ["first", "second"]);

        // A file copied again, of a package the build did not compile: no work.
        directory.write("first.rlib", "copied again");
        assert!(watch.rebuilt_since_last_look(&none).is_empty());

        // A package compiled, or whose build script ran, without a file that shows it.
        let rebuilt = watch.rebuilt_since_last_look(&second);
        assert_eq!(watch.labels(&rebuilt), ["second"]);

        // What is written before the build is no work of it.
        directory.write("first.rlib", "before the build, longer");
        watch.look_again();
        assert!(watch.rebuilt_since_last_look(&none).is_empty());
        Ok(())
    }
}
