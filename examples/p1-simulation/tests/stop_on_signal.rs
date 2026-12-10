//! A stop signal of the system stops the game in order, as `engine.stop` does (`core.md`
//! amendment 52): the test starts a process of the engine without a window — this test binary,
//! run again on one of its children below —, sends it `SIGTERM` by its exact process number once
//! its conductor plays its images, and reads how it ends. A second signal during a stop that
//! hangs — asked by `engine.stop` or by a first signal — forces the exit,
//! `engine.stop.second_signal_exit_ms` after it.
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
use t3dd_module::PresentModule;

use self::common::{Folder, Served, ask_stop, present, run_to_its_stop, started};

/// Fixed (test): what a child writes once its conductor plays its images.
const READY: &str = "t3dd-signal-test: ready";
/// Fixed (test): what a child writes once its engine stopped in order.
const STOPPED: &str = "t3dd-signal-test: stopped in order";

/// Fixed (test): the longest a child may take to play its first image, or to end once told,
/// far above what it takes on a loaded machine; past it, the child is killed and the test fails.
const BOUND: Duration = Duration::from_secs(60);
/// Fixed (test): the wait between two signals sent to a stop that hangs.
const RESEND: Duration = Duration::from_millis(200);
/// Fixed (test): the delay the child that hangs is given between the second signal and its
/// forced exit (`engine.stop.second_signal_exit_ms`).
const FORCE_AFTER_MS: &str = "--set=engine.stop.second_signal_exit_ms=300";
/// Fixed (format): the code a process forced out by `SIGTERM` ends with, 128 and the number of
/// the signal, as a shell says it.
const FORCED_BY_SIGTERM: i32 = 128 + 15;

/// Whether the child wrote that it is ready.
static SAID_READY: AtomicBool = AtomicBool::new(false);

/// Says once that the conductor plays its images.
fn say_ready(_commands: &Registry) {
    if !SAID_READY.swap(true, Ordering::Relaxed) {
        println!("{READY}");
    }
}

/// Says that the conductor plays its images, asks the stop by `engine.stop`, then never ends
/// its service: a stop that hangs.
fn say_ready_then_hang(commands: &Registry) {
    say_ready(commands);
    ask_stop(commands);
    loop {
        std::thread::sleep(BOUND);
    }
}

/// The module of the child that stops.
static READY_MODULE: Served = Served(say_ready);
/// Its entry.
static READY_ENTRY: PresentModule = present(&READY_MODULE);
/// The modules of the child that stops.
static READY_PRESENT: [&PresentModule; 1] = [&READY_ENTRY];

/// The module of the child whose service hangs.
static HANGING_MODULE: Served = Served(say_ready_then_hang);
/// Its entry.
static HANGING_ENTRY: PresentModule = present(&HANGING_MODULE);
/// The modules of the child whose service hangs.
static HANGING_PRESENT: [&PresentModule; 1] = [&HANGING_ENTRY];

/// The engine of a child: started, run until a stop is asked, stopped in order; says it.
fn run_child(modules: &'static [&'static PresentModule], more: &[&str]) {
    let folder = Folder::new();
    let (engine, _commands) = started(&folder, modules, more);
    run_to_its_stop(engine);
    println!("{STOPPED}");
}

#[test]
#[ignore = "a child of a_stop_signal_stops_the_engine_in_order: it waits for a signal"]
fn child_that_stops_on_a_signal() {
    run_child(&READY_PRESENT, &[]);
}

#[test]
#[ignore = "a child of a_second_signal_forces_the_exit_of_a_stop_that_hangs: it waits for a signal"]
fn child_whose_service_hangs() {
    run_child(&HANGING_PRESENT, &[FORCE_AFTER_MS]);
}

/// A child of this test binary that runs the ignored test `name` alone, its standard output read
/// line by line into the receiver.
struct Spawned {
    child: Child,
    lines: mpsc::Receiver<String>,
}

impl Spawned {
    fn new(name: &str) -> Self {
        let program = std::env::current_exe()
            .unwrap_or_else(|error| panic!("the test binary is known: {error}"));
        let mut child = Command::new(program)
            .args([
                name,
                "--exact",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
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

    /// Waits until the child says `what`; the lines read meanwhile are kept in `seen`.
    fn wait_for(&mut self, what: &str, seen: &mut Vec<String>) {
        let due = Instant::now() + BOUND;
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
        let _killed = self.child.kill();
        panic!("the child did not say {what:?} within {BOUND:?}: {seen:?}");
    }

    /// Sends `SIGTERM` to the child, by its exact process number.
    fn terminate(&self) {
        let sent = Command::new("kill")
            .args(["-TERM", &self.child.id().to_string()])
            .status()
            .unwrap_or_else(|error| panic!("kill runs: {error}"));
        assert!(sent.success(), "SIGTERM reaches the child");
    }

    /// How the child ended, within `bound`; `SIGTERM` sent again every `RESEND` when `resend`.
    fn ended_within(&mut self, bound: Duration, resend: bool) -> (ExitStatus, Duration) {
        let start = Instant::now();
        let mut next_send = start + RESEND;
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => return (status, start.elapsed()),
                Ok(None) => {}
                Err(error) => panic!("the child is waited for: {error}"),
            }
            if start.elapsed() > bound {
                let _killed = self.child.kill();
                let _reaped = self.child.wait();
                panic!("the child did not end within {bound:?} of the signal");
            }
            if resend && Instant::now() >= next_send {
                self.terminate();
                next_send += RESEND;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The lines the child wrote after those already read.
    fn rest(&self) -> Vec<String> {
        self.lines.try_iter().collect()
    }
}

/// One `SIGTERM`: the engine stops in order, as `engine.stop`, and the process ends in success.
/// Without the watch of the signals, the system's default ends the process on the signal.
#[test]
fn a_stop_signal_stops_the_engine_in_order() {
    let mut spawned = Spawned::new("child_that_stops_on_a_signal");
    let mut seen = Vec::new();
    spawned.wait_for(READY, &mut seen);
    spawned.terminate();
    let (status, _took) = spawned.ended_within(BOUND, false);
    seen.extend(spawned.rest());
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

/// A stop that hangs (`engine.stop` asked by a service that never ends): a second `SIGTERM`
/// forces the exit once `engine.stop.second_signal_exit_ms` has passed, with the code a shell
/// gives a process ended by `SIGTERM`.
#[test]
fn a_second_signal_forces_the_exit_of_a_stop_that_hangs() {
    let mut spawned = Spawned::new("child_whose_service_hangs");
    let mut seen = Vec::new();
    spawned.wait_for(READY, &mut seen);
    spawned.terminate();
    // Sent again until the process ends: whichever the watch reads second forces the exit.
    let (status, _took) = spawned.ended_within(BOUND, true);
    seen.extend(spawned.rest());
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
