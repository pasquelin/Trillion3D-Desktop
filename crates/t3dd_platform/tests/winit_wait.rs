//! The two tests of the loop of the module `window` that need the real loop of winit on the main
//! thread (`docs/design/presentation.md` 16.17 (n) (3), the part that is winit's own, and §3.3,
//! switching on and off in operation; amendment 22 point 9), without the harness: winit makes its
//! loop on the main thread only, once per process, and the standard harness runs each test on a
//! thread of its own. Both run in the one loop of this process, one after the other, driven by a
//! thread of the test while the main thread runs the loop.
//!
//! **Run only when asked**: they open a window, which a machine without a screen (the CI, the
//! daily check) has not. Without the variable `T3DD_WINDOW_LOOP_TESTS` set to `1`, the binary says
//! « skipped » and succeeds. To run them, on a machine with a screen:
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_platform --features conformance --test winit_wait
//! ```
//!
//! - `winit_wait_follows_the_turn_asked`: a turn asked for a window, then three more asked by the
//!   writer of the tests at each passage due, give exactly four passages that winit began because
//!   the time was reached (`StartCause::ResumeTimeReached`), each within `TURN_LATE_LIMIT` of its
//!   time; afterwards the loop waits `Wait` (read back from `ActiveEventLoop::control_flow`), and
//!   none comes at rest. The fault « `next_turn_due` read before `take_requests` » would give two
//!   for each time.
//! - `window_off_in_operation_costs_one_parked_thread`: the stop of the module (`module.disable
//!   window`) closes the window through the loop, which stays on the main thread without a window;
//!   for ten seconds nothing of the engine wakes it (no turn, no `WaitUntil`), and the passages the
//!   system gives of itself are counted and printed.

use core::num::NonZeroUsize;
use core::time::Duration;
use std::process::ExitCode;
use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use t3dd_base::MonotonicClock;
use t3dd_base::test_support::until_within;
use t3dd_module::EngineEnd;
use t3dd_platform::conformance::{
    CountingWriter, TURN_GAP, TURN_LATE_LIMIT, ask_close_all, ask_leave, test_client,
};
use t3dd_platform::settings::ClosePolicy;
use t3dd_platform::winit_backend::{WaitProbe, WinitBackend};
use t3dd_platform::{
    PumpOutlets, PumpProducers, WindowClient, WindowMode, WindowPump, WindowSettings, WindowSpec,
};

/// The variable that asks these tests to run.
const RUN: &str = "T3DD_WINDOW_LOOP_TESTS";

/// The turns the writer asks after the first.
const NEXT_TURNS: u64 = 3;

/// The time the loop is watched at rest, without a window.
const REST: Duration = Duration::from_secs(10);

/// The pause between two looks of a wait of a test.
const LOOK_PAUSE: Duration = Duration::from_millis(1);

/// The bound of the creation and the closing of a window.
const WINDOW_WAIT: Duration = Duration::from_secs(5);

/// The bytes of the title of a window of these tests.
const TITLE_BYTES: usize = 64;

/// The pixels of a line of the wheel of these tests.
const PIXELS_PER_LINE: f32 = 16.0;

/// Asks the loop of its client to leave as it drops.
struct LeaveOnDrop(WindowClient);

impl Drop for LeaveOnDrop {
    fn drop(&mut self) {
        ask_leave(&self.0);
    }
}

/// The loop never stops the engine here: the driver asks it to leave.
struct NoEnd;

impl EngineEnd for NoEnd {
    fn ask_stop(&self) {}

    fn stop_and_wait(&self) {}
}

fn sized(count: usize) -> NonZeroUsize {
    NonZeroUsize::new(count).unwrap_or(NonZeroUsize::MIN)
}

/// Fails with `why` when `held` is false.
fn check(failures: &mut Vec<String>, held: bool, why: impl FnOnce() -> String) {
    if !held {
        failures.push(why());
    }
}

/// `winit_wait_follows_the_turn_asked`: the window it opened, kept for the next test.
fn wait_follows_the_turn_asked(
    client: &WindowClient,
    writer: &CountingWriter,
    probe: &WaitProbe,
    clock: MonotonicClock,
    failures: &mut Vec<String>,
) -> Option<t3dd_platform::WindowId> {
    let spec = WindowSpec {
        title: "t3dd winit_wait".into(),
        size_px: Some([320, 200]),
        mode: WindowMode::Windowed,
        decorations: true,
        ime: false,
    };
    let Ok(id) = client.request_create(&spec) else {
        failures.push("a window is asked".to_owned());
        return None;
    };
    if !until_within(WINDOW_WAIT, LOOK_PAUSE, &mut || {
        client.window(id).is_ok_and(|view| view.created)
    }) {
        failures.push("the window is created".to_owned());
        return None;
    }
    let reached_before = probe.resume_time_reached.load(Ordering::Relaxed);
    let first = clock.now().saturating_add(TURN_GAP);
    if client.ask_turn_for_tests(id, first).is_err() {
        failures.push("the first turn is asked".to_owned());
        return Some(id);
    }
    let span = Duration::from_nanos(TURN_GAP.0.saturating_mul(NEXT_TURNS + 3));
    let count = || {
        writer
            .came
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    };
    let all = usize::try_from(NEXT_TURNS + 1).unwrap_or(usize::MAX);
    check(
        failures,
        until_within(span, LOOK_PAUSE, &mut || count() >= all),
        || format!("{all} passages due, {} came", count()),
    );
    let times = writer
        .came
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let mut asked_at = first;
    for at in &times {
        check(failures, *at >= asked_at, || {
            "a turn came before its time".to_owned()
        });
        let late = at.0.saturating_sub(asked_at.0);
        check(failures, late <= TURN_LATE_LIMIT.0, || {
            format!("a turn came {late} ns after its time")
        });
        asked_at = at.saturating_add(TURN_GAP);
    }
    // Let a passage too many come, if the realisation made one.
    std::thread::sleep(Duration::from_nanos(TURN_GAP.0));
    let reached = probe.resume_time_reached.load(Ordering::Relaxed) - reached_before;
    check(failures, reached == NEXT_TURNS + 1, || {
        format!("one passage begun by the time reached per turn: {reached} for {all}")
    });
    check(failures, !probe.waits_until.load(Ordering::Relaxed), || {
        "the loop waits Wait after the last turn".to_owned()
    });
    // At rest: no time kept, no passage begun by a time.
    std::thread::sleep(Duration::from_nanos(TURN_GAP.0));
    let at_rest = probe.resume_time_reached.load(Ordering::Relaxed) - reached_before;
    check(failures, at_rest == reached, || {
        format!("{} passages begun by a time at rest", at_rest - reached)
    });
    println!(
        "winit_wait_follows_the_turn_asked: {reached} passages begun by the time reached for {all} turns"
    );
    Some(id)
}

/// `window_off_in_operation_costs_one_parked_thread`.
fn off_in_operation(
    client: &WindowClient,
    id: t3dd_platform::WindowId,
    probe: &WaitProbe,
    failures: &mut Vec<String>,
) {
    ask_close_all(client);
    check(
        failures,
        until_within(WINDOW_WAIT, LOOK_PAUSE, &mut || client.window(id).is_err()),
        || "the stop of the module closes the window through the loop".to_owned(),
    );
    let mut windows = Vec::new();
    let passages_before = probe.passages.load(Ordering::Relaxed);
    let reached_before = probe.resume_time_reached.load(Ordering::Relaxed);
    std::thread::sleep(REST);
    let passages = probe.passages.load(Ordering::Relaxed) - passages_before;
    let reached = probe.resume_time_reached.load(Ordering::Relaxed) - reached_before;
    client.windows(&mut windows);
    check(failures, windows.is_empty(), || "no window left".to_owned());
    check(failures, reached == 0, || {
        format!("{reached} passages begun by a time without a window")
    });
    check(failures, !probe.waits_until.load(Ordering::Relaxed), || {
        "the loop without a window waits Wait".to_owned()
    });
    println!(
        "window_off_in_operation_costs_one_parked_thread: {passages} passages of the loop in {} s without a window, given by the system",
        REST.as_secs()
    );
}

fn main() -> ExitCode {
    if std::env::var(RUN).as_deref() != Ok("1") {
        println!(
            "winit_wait: skipped (they open a window): set {RUN}=1 on a machine with a screen"
        );
        return ExitCode::SUCCESS;
    }
    let backend = match WinitBackend::new() {
        Ok(backend) => backend,
        Err(refused) => {
            println!("winit_wait: the loop of winit is refused: {refused}");
            return ExitCode::FAILURE;
        }
    };
    let probe = backend.probe();
    let client = test_client(sized(4), sized(16), sized(2), sized(TITLE_BYTES));
    let clock = MonotonicClock::start();
    let writer = CountingWriter::default();
    writer.remaining.store(NEXT_TURNS, Ordering::Relaxed);
    let settings = WindowSettings {
        pump_class: t3dd_tasks::DedicatedClass::Critical,
        max: sized(4),
        request_capacity: sized(16),
        display_max: sized(2),
        title_max_bytes: sized(TITLE_BYTES),
        read_retries: 4,
        close_policy: ClosePolicy::Notify,
        initial_size_permille: 500,
        pixels_per_line: PIXELS_PER_LINE,
    };
    let Ok(mut pump) = WindowPump::new(
        None,
        Box::new(backend),
        PumpProducers::none(),
        &client,
        PumpOutlets::default(),
        &settings,
        clock,
    ) else {
        println!("winit_wait: the pump is made");
        return ExitCode::FAILURE;
    };
    pump.write_turns_with(writer.clone());
    let driver_client = client.clone();
    let driver = std::thread::spawn(move || {
        // The loop is asked to leave however the driver ends, a panic included.
        let _leave = LeaveOnDrop(driver_client.clone());
        let mut failures = Vec::new();
        if let Some(id) =
            wait_follows_the_turn_asked(&driver_client, &writer, &probe, clock, &mut failures)
        {
            off_in_operation(&driver_client, id, &probe, &mut failures);
        }
        failures
    });
    let ran = pump.run(&NoEnd);
    let failures = driver
        .join()
        .unwrap_or_else(|_| vec!["the driver panicked".to_owned()]);
    if let Err(fault) = ran {
        println!("winit_wait: the loop left on a fault: {fault}");
        return ExitCode::FAILURE;
    }
    if failures.is_empty() {
        println!("winit_wait: 2 passed");
        ExitCode::SUCCESS
    } else {
        for failure in &failures {
            println!("winit_wait: FAILED: {failure}");
        }
        ExitCode::FAILURE
    }
}
