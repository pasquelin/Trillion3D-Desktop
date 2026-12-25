//! The route of the stop signals, on the systems that send them: what the thread that hears them
//! does, the system's handler aside (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 53). The signals themselves are sent to
//! a process of the engine by the test `stop_on_signal` of `p1-simulation`, on the systems of the
//! Unix family.

use std::process::ExitCode;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use t3dd_command::Registry;

use super::{SignalOutcome, SignalRoute};
use crate::ExitCause;
use crate::engine_commands::StopAsk;
use crate::service_only::test_host::host;
use crate::settings::foundation::StopSettings;
use t3dd_base::test_support::TEST_WAIT_LIMIT;

/// Fixed (test): a delay of a signal during a stop no test reaches.
const NEVER_REACHED_MS: u32 = 600_000;

/// The route of the host whose registry is `commands`, a signal during a stop waiting
/// `exit_after_ms`.
fn route(commands: &Arc<Registry>, exit_after_ms: u32) -> SignalRoute {
    SignalRoute::of_host(Arc::downgrade(commands), &exits_after(exit_after_ms))
}

/// The settings of a signal during a stop that waits `exit_after_ms`.
fn exits_after(exit_after_ms: u32) -> StopSettings {
    StopSettings {
        second_signal_exit_ms: exit_after_ms,
        ..StopSettings::default()
    }
}

/// A program that outlives its engine is told once, by the first signal; the next one ends the process
/// if the program has not ended in time, and waits for nothing once it has. Fault to see failing: told
/// at each signal, a program that hangs could not be ended.
#[test]
fn a_program_is_told_once_then_forced() {
    let (told, tells) = mpsc::channel();
    let tell = Box::new(move || {
        let _sent = told.send(());
    });
    let route = SignalRoute::of_program(tell, &exits_after(0));
    assert_eq!(route.on_signal("SIGTERM"), SignalOutcome::StopAsked);
    assert_eq!(route.on_signal("SIGTERM"), SignalOutcome::ExitNow);
    assert_eq!(tells.iter().count(), 1, "told once");
    route.end();
    assert_eq!(route.on_signal("SIGINT"), SignalOutcome::StopEnded);
}

/// The request of the stop of the host whose registry is `commands`.
fn request(commands: &Registry) -> &StopAsk {
    let Some(ask) = t3dd_command::published::<StopAsk>(commands) else {
        panic!("the request of the stop is published");
    };
    ask
}

/// The first signal asks the stop, as `engine.stop`; a second one waits for the end of the stop,
/// and returns once it ends, the process kept.
#[test]
fn the_first_signal_asks_the_stop_and_a_second_waits_for_its_end() {
    let test = host(&[]);
    let commands = test.host.commands();
    let route = Arc::new(route(commands, NEVER_REACHED_MS));
    assert_eq!(route.on_signal("SIGTERM"), SignalOutcome::StopAsked);
    let (sender, outcome) = mpsc::channel();
    let second = Arc::clone(&route);
    let waiting = std::thread::spawn(move || {
        let _sent = sender.send(second.on_signal("SIGINT"));
    });
    assert_eq!(
        outcome.recv_timeout(Duration::from_millis(50)),
        Err(mpsc::RecvTimeoutError::Timeout),
        "the second signal waits for the end of the stop"
    );
    route.end();
    assert_eq!(
        outcome.recv_timeout(TEST_WAIT_LIMIT),
        Ok(SignalOutcome::StopEnded)
    );
    if waiting.join().is_err() {
        panic!("the thread of the second signal panicked");
    }
    assert_eq!(
        request(commands).take(),
        Some(ExitCause::Asked),
        "the first signal asked the stop"
    );
}

/// A second signal whose delay passes before the end of the stop ends the process.
#[test]
fn a_second_signal_past_its_delay_ends_the_process() {
    let test = host(&[]);
    let route = route(test.host.commands(), 0);
    assert_eq!(route.on_signal("SIGTERM"), SignalOutcome::StopAsked);
    assert_eq!(route.on_signal("SIGTERM"), SignalOutcome::ExitNow);
}

/// A run that took the request of the stop ended it: the next run's first signal asks the stop
/// again, it ends nothing.
#[test]
fn the_first_signal_of_a_next_run_asks_the_stop_again() {
    let test = host(&[]);
    let commands = test.host.commands();
    let route = route(commands, 0);
    assert_eq!(route.on_signal("SIGTERM"), SignalOutcome::StopAsked);
    assert_eq!(request(commands).end_of_run(), (ExitCause::Asked, false));
    assert_eq!(route.on_signal("SIGTERM"), SignalOutcome::StopAsked);
}

/// A first signal while a stop asked by `engine.stop` waits counts as a signal during a stop.
#[test]
fn a_signal_while_engine_stop_waits_counts_as_a_second() {
    let test = host(&[]);
    let commands = test.host.commands();
    let route = route(commands, 0);
    assert!(request(commands).ask(ExitCause::Asked), "engine.stop asks");
    assert_eq!(route.on_signal("SIGTERM"), SignalOutcome::ExitNow);
}

/// Once the stop has begun, a signal no longer reaches the registry the stop ends, and counts as
/// a signal during a stop.
#[test]
fn a_signal_once_the_stop_began_asks_nothing_of_the_registry() {
    let test = host(&[]);
    let commands = test.host.commands();
    let route = route(commands, 0);
    route.stop_asking();
    assert_eq!(route.on_signal("SIGHUP"), SignalOutcome::ExitNow);
    assert_eq!(
        request(commands).take(),
        None,
        "nothing asked of the registry"
    );
}

/// A host without a track asleep between two lots: a signal heard on another thread wakes its
/// loop, which takes the stop and ends in success while its server still waits. Without the
/// waker its request holds, the loop would sleep until the server ends, `TEST_WAIT_LIMIT` later.
#[test]
fn a_signal_wakes_a_host_without_a_track_that_sleeps() {
    let test = host(&[]);
    let route = Arc::new(route(test.host.commands(), NEVER_REACHED_MS));
    let (release, released) = mpsc::channel::<()>();
    let start = Instant::now();
    let (code, _report) = test.host.serve_and_report(Box::new(move |_served| {
        // The loop is left to fall asleep, then the signal comes from this thread; the server
        // waits until the test lets it go, after the stop, or until `TEST_WAIT_LIMIT`.
        std::thread::sleep(Duration::from_millis(50));
        let _asked = route.on_signal("SIGTERM");
        let _released = released.recv_timeout(TEST_WAIT_LIMIT);
        Ok(())
    }));
    let took = start.elapsed();
    drop(release);
    assert_eq!(code, ExitCode::SUCCESS, "the host stopped on the signal");
    assert!(
        took < TEST_WAIT_LIMIT,
        "the loop woke on the signal, not at the end of its server: {took:?}"
    );
}
