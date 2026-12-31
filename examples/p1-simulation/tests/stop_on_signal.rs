//! A stop signal of the system stops the game in order, as `engine.stop` does (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
//! the test starts a process of the engine without a window — this test binary,
//! run again on one of its children below —, sends it `SIGTERM` by its exact process number once
//! its conductor plays its images, and reads how it ends. A signal during a stop — asked by a
//! first signal, by `engine.stop` or by a panic, or under way — forces the exit of a stop that
//! hangs, `engine.stop.second_signal_exit_ms` after it.
//!
//! The children are tests marked ignored: run alone, they would wait for a signal. Under Windows
//! no test here runs: the console events reach the engine by the same route, which the unit tests
//! of the facade hold.

#![cfg(unix)]

mod common;

use std::io::{BufRead as _, BufReader};
use std::os::unix::process::ExitStatusExt as _;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use t3dd_command::Registry;
use t3dd_engine::settings::foundation::StopSettings;
use t3dd_module::PresentModule;

use self::common::{Folder, Served, ask_stop, nothing_at_stop, present, run_to_its_stop, started};
use t3dd_base::test_support::TEST_WAIT_LIMIT;

/// Fixed (test): what a child writes once the test may send its signal: its conductor plays its
/// images, or its stop in order hangs.
const READY: &str = "t3dd-signal-test: ready";
/// Fixed (test): what a child writes when its stop in order reaches its module: a stop was asked.
const STOPPING: &str = "t3dd-signal-test: stop under way";
/// Fixed (test): what a child writes once its engine stopped in order.
const STOPPED: &str = "t3dd-signal-test: stopped in order";
/// Fixed (test): the delay the child that hangs is given between the signal and its forced exit
/// (`engine.stop.second_signal_exit_ms`).
const FORCE_AFTER_MS: &str = "--set=engine.stop.second_signal_exit_ms=300";
/// Fixed (test): the delay the child whose stop hangs after its first signal is given before its forced
/// exit (`engine.stop.first_signal_exit_ms`).
const BOUND_MS: &str = "--set=engine.stop.first_signal_exit_ms=300";
/// Fixed (format): the code a process forced out by `SIGTERM` ends with, 128 and the number of
/// the signal, as a shell says it.
const FORCED_BY_SIGTERM: i32 = 128 + libc::SIGTERM;
/// Fixed (test): how long a process sent a signal it ignores is watched before the test goes on,
/// far above the time the engine takes to begin its stop.
const IGNORED_FOR: Duration = Duration::from_millis(500);

/// Whether the child wrote that it is ready.
static SAID_READY: AtomicBool = AtomicBool::new(false);

/// Says once that the conductor plays its images.
fn say_ready(_commands: &Registry) {
    if !SAID_READY.swap(true, Ordering::Relaxed) {
        println!("{READY}");
    }
}

/// Says that the stop in order reached the module.
fn say_stopping() {
    println!("{STOPPING}");
}

/// Whether the child whose stop hangs asked its stop.
static ASKED: AtomicBool = AtomicBool::new(false);

/// Asks the stop by `engine.stop`, once.
fn ask_the_stop(commands: &Registry) {
    if !ASKED.swap(true, Ordering::Relaxed) {
        ask_stop(commands);
    }
}

/// In the stop in order, says that the stop goes on, then never ends the stop of the module: a
/// stop that hangs, which the signal the test sends then comes during.
fn say_ready_then_hang() {
    println!("{READY}");
    loop {
        std::thread::sleep(TEST_WAIT_LIMIT);
    }
}

/// The module of the child that stops.
static READY_MODULE: Served = Served(say_ready, nothing_at_stop);
/// Its entry.
static READY_ENTRY: PresentModule = present(&READY_MODULE);
/// The modules of the child that stops.
static READY_PRESENT: [&PresentModule; 1] = [&READY_ENTRY];

/// The module of the child that says its stop.
static SAYING_MODULE: Served = Served(say_ready, say_stopping);
/// Its entry.
static SAYING_ENTRY: PresentModule = present(&SAYING_MODULE);
/// The modules of the child that says its stop.
static SAYING_PRESENT: [&PresentModule; 1] = [&SAYING_ENTRY];

/// The module of the child that outlives its engine, which it stops itself.
static STOPPING_MODULE: Served = Served(ask_the_stop, nothing_at_stop);
/// Its entry.
static STOPPING_ENTRY: PresentModule = present(&STOPPING_MODULE);
/// The modules of the child that outlives its engine.
static STOPPING_PRESENT: [&PresentModule; 1] = [&STOPPING_ENTRY];

/// The module of the child whose stop hangs.
static HANGING_MODULE: Served = Served(ask_the_stop, say_ready_then_hang);
/// Its entry.
static HANGING_ENTRY: PresentModule = present(&HANGING_MODULE);
/// The modules of the child whose stop hangs.
static HANGING_PRESENT: [&PresentModule; 1] = [&HANGING_ENTRY];

/// In the stop in order, never ends the stop of the module.
fn hang() {
    loop {
        std::thread::sleep(TEST_WAIT_LIMIT);
    }
}

/// The module of the child whose stop hangs after the signal that asked it.
static BOUNDED_MODULE: Served = Served(say_ready, hang);
/// Its entry.
static BOUNDED_ENTRY: PresentModule = present(&BOUNDED_MODULE);
/// The modules of the child whose stop hangs after the signal that asked it.
static BOUNDED_PRESENT: [&PresentModule; 1] = [&BOUNDED_ENTRY];

/// The engine of a child: started, run until a stop is asked, stopped in order; says it.
fn run_child(modules: &'static [&'static PresentModule], more: &[&str]) {
    let folder = Folder::new();
    let (engine, _commands) = started(&folder, modules, more);
    run_to_its_stop(engine);
    println!("{STOPPED}");
}

#[test]
#[ignore = "a child of a_signal_the_launcher_ignores_stays_ignored: it waits for a signal"]
fn child_that_says_its_stop() {
    run_child(&SAYING_PRESENT, &[]);
}

#[test]
#[ignore = "a child of a_stop_signal_stops_the_engine_in_order: it waits for a signal"]
fn child_that_stops_on_a_signal() {
    run_child(&READY_PRESENT, &[]);
}

#[test]
#[ignore = "a child of a_signal_during_a_stop_that_hangs_forces_the_exit: it waits for a signal"]
fn child_whose_stop_hangs() {
    run_child(&HANGING_PRESENT, &[FORCE_AFTER_MS]);
}

#[test]
#[ignore = "a child of one_signal_ends_a_stop_that_hangs: it waits for a signal"]
fn child_whose_stop_hangs_after_one_signal() {
    run_child(&BOUNDED_PRESENT, &[BOUND_MS]);
}

#[test]
#[ignore = "a child of a_program_that_outlives_its_engine_closes_on_a_signal: it waits for a signal"]
fn child_that_outlives_its_engine() {
    let (told, tells) = mpsc::channel();
    let tell = Box::new(move || {
        let _sent = told.send(());
    });
    let watch = t3dd_engine::ProgramStopWatch::start(&StopSettings::default(), tell);
    assert!(watch.is_some(), "the signals are listened to");
    let folder = Folder::new();
    let (engine, _commands) = started(&folder, &STOPPING_PRESENT, &[]);
    run_to_its_stop(engine);
    // Its engine stopped by `engine.stop`: the program goes on, until the system asks its end.
    println!("{READY}");
    if tells.recv_timeout(TEST_WAIT_LIMIT).is_ok() {
        println!("{STOPPED}");
    }
}

/// This test binary, which its children run again.
fn program() -> std::path::PathBuf {
    std::env::current_exe().unwrap_or_else(|error| panic!("the test binary is known: {error}"))
}

/// A child of this test binary that runs the ignored test `name` alone, its standard output read
/// line by line into the receiver.
struct Spawned {
    child: Child,
    lines: mpsc::Receiver<String>,
}

impl Spawned {
    fn new(name: &str) -> Self {
        Self::launched(Command::new(program()), name, Stdio::inherit())
    }

    /// The child `name`, its standard error a pipe whose reading end is closed at once: any
    /// write there fails.
    fn with_standard_error_gone(name: &str) -> Self {
        let mut spawned = Self::launched(Command::new(program()), name, Stdio::piped());
        drop(spawned.child.stderr.take());
        spawned
    }

    /// The child `name`, launched by `nohup`, which ignores `SIGHUP` for it and runs it as the
    /// same process.
    fn under_nohup(name: &str) -> Self {
        let mut launcher = Command::new("nohup");
        let _program = launcher.arg(program());
        Self::launched(launcher, name, Stdio::inherit())
    }

    /// The child `name`, launched by `command`, its standard error `errors`.
    fn launched(mut command: Command, name: &str, errors: Stdio) -> Self {
        let mut child = command
            .args([
                name,
                "--exact",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(errors)
            .spawn()
            .unwrap_or_else(|error| panic!("the child {name} starts: {error}"));
        let Some(output) = child.stdout.take() else {
            panic!("the standard output of the child is piped");
        };
        let (sender, lines) = mpsc::channel();
        let _reader = std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        Self { child, lines }
    }

    /// The lines the child wrote after those already read, until it closes its output,
    /// `TEST_WAIT_LIMIT` at most.
    fn rest(&self) -> Vec<String> {
        let due = Instant::now() + TEST_WAIT_LIMIT;
        let mut rest = Vec::new();
        while let Some(left) = due.checked_duration_since(Instant::now()) {
            match self.lines.recv_timeout(left) {
                Ok(line) => rest.push(line),
                Err(_) => break,
            }
        }
        rest
    }

    /// Waits until the child says `what`; the lines read meanwhile are kept in `seen`.
    fn wait_for(&mut self, what: &str, seen: &mut Vec<String>) {
        let due = Instant::now() + TEST_WAIT_LIMIT;
        while let Some(left) = due.checked_duration_since(Instant::now()) {
            match self.lines.recv_timeout(left) {
                Ok(line) => {
                    let found = line.contains(what);
                    seen.push(line);
                    if found {
                        return;
                    }
                }
                Err(_) => break,
            }
        }
        panic!("the child did not say {what:?} within {TEST_WAIT_LIMIT:?}: {seen:?}");
    }

    /// Sends `SIGTERM` to the child, by its exact process number.
    fn terminate(&self) {
        self.send("-TERM");
    }

    /// Sends `SIGTERM` to the child, then gives how it ended; the lines it wrote meanwhile are
    /// kept in `seen`.
    fn terminated(&mut self, seen: &mut Vec<String>) -> ExitStatus {
        self.terminate();
        let status = self.ended();
        seen.extend(self.rest());
        status
    }

    /// Waits until the child says it is ready, then `terminated`: how it ended, and every line it
    /// wrote.
    fn terminated_when_ready(&mut self) -> (ExitStatus, Vec<String>) {
        let mut seen = Vec::new();
        self.wait_for(READY, &mut seen);
        let status = self.terminated(&mut seen);
        (status, seen)
    }

    /// Sends the signal `flag` (`-TERM`, `-HUP`) to the child, by its exact process number.
    fn send(&self, flag: &str) {
        let sent = Command::new("kill")
            .args([flag, &self.child.id().to_string()])
            .status()
            .unwrap_or_else(|error| panic!("kill runs: {error}"));
        assert!(sent.success(), "{flag} reaches the child");
    }

    /// How the child ended, within `TEST_WAIT_LIMIT`.
    fn ended(&mut self) -> ExitStatus {
        let mut status = None;
        let _ended = t3dd_base::test_support::until_within(
            TEST_WAIT_LIMIT,
            t3dd_base::test_support::TEST_PAUSE,
            &mut || {
                status = self
                    .child
                    .try_wait()
                    .unwrap_or_else(|error| panic!("the child is waited for: {error}"));
                status.is_some()
            },
        );
        status.unwrap_or_else(|| {
            panic!("the child did not end within {TEST_WAIT_LIMIT:?} of the signal")
        })
    }
}

impl Drop for Spawned {
    /// A child left by a failed test is ended and reaped: none outlives the test.
    fn drop(&mut self) {
        let _killed = self.child.kill();
        let _reaped = self.child.wait();
    }
}

/// One `SIGTERM`: the engine stops in order, as `engine.stop`, and the process ends in success.
/// Without the watch of the signals, the system's default ends the process on the signal.
#[test]
fn a_stop_signal_stops_the_engine_in_order() {
    let mut spawned = Spawned::new("child_that_stops_on_a_signal");
    let (status, seen) = spawned.terminated_when_ready();
    assert_eq!(
        status.signal(),
        None,
        "the process is not ended by the signal: {status:?}"
    );
    assert_eq!(status.code(), Some(0), "the stop asked ends in success");
    assert!(
        seen.iter().any(|line| line.contains(STOPPED)),
        "the engine stopped in order: {seen:?}"
    );
}

/// A program whose engine stopped goes on; one `SIGTERM` then has it close in order. Fault to see
/// failing: no watch of its own, the system ends it at once, with what it did not save.
#[test]
fn a_program_that_outlives_its_engine_closes_on_a_signal() {
    let mut spawned = Spawned::new("child_that_outlives_its_engine");
    let (status, seen) = spawned.terminated_when_ready();
    assert_eq!(
        (status.signal(), status.code()),
        (None, Some(0)),
        "{seen:?}"
    );
    assert!(
        seen.iter().any(|line| line.contains(STOPPED)),
        "the program closed in order: {seen:?}"
    );
}

/// A stop that hangs (`engine.stop` asked, then a stop of a module that never ends): one `SIGTERM` during
/// it forces the exit once `engine.stop.second_signal_exit_ms` has passed, with the code a shell
/// gives a process ended by `SIGTERM`.
#[test]
fn a_signal_during_a_stop_that_hangs_forces_the_exit() {
    let mut spawned = Spawned::new("child_whose_stop_hangs");
    let (status, seen) = spawned.terminated_when_ready();
    assert_eq!(
        status.signal(),
        None,
        "the process is not ended by the signal: {status:?}"
    );
    assert_eq!(status.code(), Some(FORCED_BY_SIGTERM), "{status:?}");
    assert!(
        !seen.iter().any(|line| line.contains(STOPPED)),
        "the stop never ended: {seen:?}"
    );
}

/// One `SIGTERM`, the only one a supervisor sends, asks a stop that then hangs: the process ends all
/// the same, `engine.stop.first_signal_exit_ms` after it, with the code of the signal. Fault seen
/// failing: without that bound, the process never ends (request 170).
#[test]
fn one_signal_ends_a_stop_that_hangs() {
    let mut spawned = Spawned::new("child_whose_stop_hangs_after_one_signal");
    let (status, seen) = spawned.terminated_when_ready();
    assert_eq!(status.code(), Some(FORCED_BY_SIGTERM), "{status:?}");
    assert!(
        !seen.iter().any(|line| line.contains(STOPPED)),
        "the stop never ended: {seen:?}"
    );
}

/// Launched by `nohup`, which ignores `SIGHUP`: the engine leaves it ignored — no stop is asked
/// after a `SIGHUP`, as the child says no stop under way —, then stops in order on `SIGTERM`.
/// Without the reading of the disposition, the `SIGHUP` would stop the engine.
#[test]
fn a_signal_the_launcher_ignores_stays_ignored() {
    let mut spawned = Spawned::under_nohup("child_that_says_its_stop");
    let mut seen = Vec::new();
    spawned.wait_for(READY, &mut seen);
    spawned.send("-HUP");
    std::thread::sleep(IGNORED_FOR);
    seen.extend(spawned.lines.try_iter());
    assert!(
        !seen.iter().any(|line| line.contains(STOPPING)),
        "no stop is asked before SIGTERM: {seen:?}"
    );
    match spawned.child.try_wait() {
        Ok(None) => {}
        Ok(Some(status)) => panic!("SIGHUP ended the process: {status:?}, {seen:?}"),
        Err(error) => panic!("the child is waited for: {error}"),
    }
    let status = spawned.terminated(&mut seen);
    assert_eq!(
        status.code(),
        Some(0),
        "SIGTERM stops it in order: {status:?}"
    );
    assert!(
        seen.iter().any(|line| line.contains(STOPPING))
            && seen.iter().any(|line| line.contains(STOPPED)),
        "SIGTERM asked the stop and the engine stopped in order: {seen:?}"
    );
}

/// The same forced exit, the standard error of the process gone (a terminal closed): a write
/// there that fails is passed over, nothing panics before the exit.
#[test]
fn a_forced_exit_ends_the_process_with_its_standard_error_gone() {
    let mut spawned = Spawned::with_standard_error_gone("child_whose_stop_hangs");
    let (status, _) = spawned.terminated_when_ready();
    assert_eq!(status.code(), Some(FORCED_BY_SIGTERM), "{status:?}");
}
