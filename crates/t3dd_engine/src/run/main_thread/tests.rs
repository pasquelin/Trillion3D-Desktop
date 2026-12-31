//! The main thread given to a loop of the system: a module of the tests named `window` gives the
//! door a loop that records where it ran and what it saw, then leaves as each test asks — alone,
//! by stopping the engine itself, or when the facade asks it to leave.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::thread::ThreadId;

use t3dd_base::NO_MODULES;
use t3dd_base::sync::{CondvarThroughPoison, MutexThroughPoison};
use t3dd_base::test_support::{Lift, TestFolder};
use t3dd_base::{EngineError, HostKind, HostProfile, HostSet, ModuleName};
use t3dd_command::Registry;
use t3dd_module::{
    BuildMark, EngineEnd, InitialState, LoopLeave, MainThreadDoor, MainThreadLoop,
    ModuleDefinition, PrepareContext, PreparedModule, PresentModule, RunningModule,
};
use t3dd_tasks::{AttachedRole, CoreOccupancy, DedicatedRole, SchedulerHandle, ThreadKind};

use super::{CONDUCTOR_THREAD, ExitCause, ExitReport};
use crate::engine_commands::StopAsk;
use crate::run::tests::launch_in;
use crate::run::{Engine, EngineBuilder, EngineSide};
use crate::service_only::test_host::ONE_AT_A_TIME;

/// Fixed (test): the longest a loop of the tests waits to be asked to leave, far past the stop of
/// a host on a machine loaded past a hundred threads ready (60 s was passed there).
const LEAVE_BOUND: std::time::Duration = std::time::Duration::from_secs(600);

/// Set by a test: the thread of the conductor panics once ordered to run.
static PANIC_ON_RUN: AtomicBool = AtomicBool::new(false);

/// The requests of the stop the main thread made to the conductor.
static STOP_REQUESTS: AtomicU32 = AtomicU32::new(0);

/// Counts a request of the stop the main thread made to the conductor.
pub(super) fn stop_requested() {
    STOP_REQUESTS.fetch_add(1, Ordering::SeqCst);
}

/// The last words the threads of the conductor sent, counted as each is let go.
static LAST_WORDS: AtomicU32 = AtomicU32::new(0);

/// The ends of a thread of the conductor the main thread waited for (`after_the_end`).
static ENDS_AWAITED: AtomicU32 = AtomicU32::new(0);

/// Counts an end of a thread of the conductor the main thread waited for.
pub(super) fn end_awaited() {
    ENDS_AWAITED.fetch_add(1, Ordering::SeqCst);
}

/// Counts a last word sent by a thread of the conductor.
pub(super) fn last_word_sent() {
    LAST_WORDS.fetch_add(1, Ordering::SeqCst);
}

/// Panics when a test asked it: a panic of the thread of the conductor, which no module can make
/// there.
pub(super) fn panic_if_asked() {
    assert!(
        !PANIC_ON_RUN.swap(false, Ordering::SeqCst),
        "a panic of the thread of the conductor, asked by a test"
    );
}

/// How the loop of the test leaves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Leaving {
    /// At once, as when the system ends the program.
    Alone,
    /// After it stopped the engine itself, as a window closed with the policy `stop`.
    StopsTheEngine,
    /// When the facade asks it, after it asked the stop as `engine.stop` does.
    AsksTheStop,
    /// When the facade asks it, after it asked the stop by the end it is lent, serving on.
    AsksItsEnd,
    /// As `AsksItsEnd`, then asks the stop again once asked to leave, the run ended.
    AsksItsEndTwice,
    /// When the facade asks it, asking nothing.
    WhenAsked,
    /// On a fault.
    Fails,
    /// On a panic.
    Panics,
}

/// What the loop of the test records.
#[derive(Default)]
struct Seen {
    /// The thread it ran on.
    ran_on: Option<ThreadId>,
    /// Whether the thread of the conductor and its attachment were listed while it ran.
    conductor_listed: bool,
    /// The calls of `stop_and_wait` that returned.
    ended_by_the_loop: u32,
    /// Whether the thread of the conductor had ended when the first `stop_and_wait` returned.
    ended_at_the_return: bool,
}

/// The probe of a test: how its loop leaves, what it saw, and the requests to leave.
struct Probe {
    leaving: Mutex<Leaving>,
    seen: Mutex<Seen>,
    door_found: AtomicBool,
    asked_to_leave: AtomicU32,
    leave: (Mutex<bool>, Condvar),
    /// The registry of commands lent to the last preparation, held weakly.
    commands: Mutex<Option<Weak<Registry>>>,
}

/// The probe of the running test (the tests run one at a time).
static PROBE: Probe = Probe {
    leaving: Mutex::new(Leaving::Alone),
    seen: Mutex::new(Seen {
        ran_on: None,
        conductor_listed: false,
        ended_by_the_loop: 0,
        ended_at_the_return: false,
    }),
    door_found: AtomicBool::new(false),
    asked_to_leave: AtomicU32::new(0),
    leave: (Mutex::new(false), Condvar::new()),
    commands: Mutex::new(None),
};

impl Probe {
    /// Made ready for a test whose loop leaves as `leaving` says.
    fn ready(&self, leaving: Leaving) {
        *self.leaving.locked() = leaving;
        *self.seen.locked() = Seen::default();
        self.door_found.store(false, Ordering::SeqCst);
        self.asked_to_leave.store(0, Ordering::SeqCst);
        *self.leave.0.locked() = false;
        *self.commands.locked() = None;
    }

    /// Asks the stop of the engine as `engine.stop` does, through the registry lent to the last
    /// preparation.
    fn ask_the_stop(&self) {
        let commands = self.commands.locked().as_ref().and_then(Weak::upgrade);
        if let Some(commands) = commands
            && let Some(ask) = t3dd_command::published::<StopAsk>(&commands)
        {
            let _first = ask.ask(ExitCause::Asked);
        }
    }

    /// Waits until the loop is asked to leave; fails past `LEAVE_BOUND`, the request never
    /// come.
    fn wait_for_leave(&self) {
        let asked = self.leave.0.locked();
        let (asked, waited) = self
            .leave
            .1
            .wait_timeout_while_locked(asked, LEAVE_BOUND, |asked| !*asked);
        assert!(
            *asked && !waited.timed_out(),
            "the loop is asked to leave within {LEAVE_BOUND:?}"
        );
    }
}

/// What asks the loop of the test to leave.
struct ProbeLeave;

impl LoopLeave for ProbeLeave {
    fn leave(&self) {
        PROBE.asked_to_leave.fetch_add(1, Ordering::SeqCst);
        *PROBE.leave.0.locked() = true;
        PROBE.leave.1.notify_all();
    }
}

/// The loop of the test: the scheduler, held weakly.
struct ProbeLoop {
    scheduler: Option<SchedulerHandle>,
}

impl MainThreadLoop for ProbeLoop {
    fn run(self: Box<Self>, end: &dyn EngineEnd) -> Result<(), EngineError> {
        let listed = self
            .scheduler
            .as_ref()
            .and_then(|handle| handle.scheduler().ok())
            .is_some_and(|scheduler| {
                let threads = scheduler.thread_list();
                let dedicated = threads.iter().any(|thread| {
                    thread.name == CONDUCTOR_THREAD
                        && thread.kind == ThreadKind::Dedicated(DedicatedRole::Service)
                });
                let attached = threads
                    .iter()
                    .any(|thread| thread.kind == ThreadKind::Attached(AttachedRole::Conductor));
                dedicated && attached
            });
        {
            let mut seen = PROBE.seen.locked();
            seen.ran_on = Some(std::thread::current().id());
            seen.conductor_listed = listed;
        }
        let leaving = *PROBE.leaving.locked();
        match leaving {
            Leaving::Alone => {}
            Leaving::StopsTheEngine => {
                let awaited = ENDS_AWAITED.load(Ordering::SeqCst);
                end.stop_and_wait();
                // The return waited for the end of the thread (its hold of `alive` fallen) and
                // closed the file of the journal: a loop that never returns finds both done.
                let ended = ENDS_AWAITED.load(Ordering::SeqCst) > awaited;
                // A second call returns at once.
                end.stop_and_wait();
                let mut seen = PROBE.seen.locked();
                seen.ended_by_the_loop += 1;
                seen.ended_at_the_return = ended;
            }
            Leaving::AsksTheStop => {
                PROBE.ask_the_stop();
                PROBE.wait_for_leave();
            }
            Leaving::AsksItsEnd => {
                end.ask_stop();
                PROBE.wait_for_leave();
            }
            Leaving::AsksItsEndTwice => {
                end.ask_stop();
                PROBE.wait_for_leave();
                end.ask_stop();
            }
            Leaving::WhenAsked => PROBE.wait_for_leave(),
            Leaving::Fails => {
                return Err(EngineError::new(
                    t3dd_module::codes::STEP_FAILED,
                    t3dd_base::message!("the loop of the test fails"),
                ));
            }
            Leaving::Panics => panic!("the loop of the test panics"),
        }
        Ok(())
    }
}

/// The module of the tests named `window`: its preparation gives the door its loop, when the
/// registry of commands holds a door.
struct Window;

impl ModuleDefinition for Window {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        if let Some(door) = t3dd_command::published::<MainThreadDoor>(context.commands()) {
            PROBE.door_found.store(true, Ordering::SeqCst);
            let scheduler = t3dd_command::published::<SchedulerHandle>(context.commands())
                .and_then(|handle| handle.scheduler().ok())
                .map(|scheduler| SchedulerHandle::new(&scheduler));
            *PROBE.commands.locked() = Some(Arc::downgrade(&context.shared_commands()));
            let run = ProbeLoop { scheduler };
            door.give(Box::new(run), Arc::new(ProbeLeave))?;
        }
        Ok(Box::new(Window))
    }
}

impl PreparedModule for Window {
    t3dd_module::installs_as_is!();
}

impl RunningModule for Window {
    t3dd_module::trims_nothing!();

    t3dd_module::stops_nothing!();
}

/// The module `window` of the tests, on at the start.
static WINDOW: PresentModule = PresentModule::new(
    t3dd_module::MAIN_THREAD_MODULE,
    &[],
    HostSet::of(&[HostKind::Game]),
    &Window,
);

/// The module `window` of the tests, left off at the start.
static WINDOW_OFF: PresentModule = PresentModule {
    initial_state: InitialState {
        development: false,
        shipped: false,
    },
    ..PresentModule::new(
        t3dd_module::MAIN_THREAD_MODULE,
        &[],
        HostSet::of(&[HostKind::Game]),
        &Window,
    )
};

/// A module of the tests that is not the window.
static OTHER: PresentModule = PresentModule::new(
    ModuleName("watcher"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &Window,
);

static WITH_WINDOW: [&PresentModule; 1] = [&WINDOW];
static WITH_WINDOW_OFF: [&PresentModule; 1] = [&WINDOW_OFF];
static WITHOUT_WINDOW: [&PresentModule; 1] = [&OTHER];

/// An engine of the profile `profile` with the modules `present`, started on the folder `name`
/// of the test; the folder, removed at the end.
fn started(
    name: &str,
    profile: HostProfile,
    present: &'static [&'static PresentModule],
) -> (Engine, TestFolder) {
    started_with(name, profile, present, &[])
}

/// An engine as `started` makes it, its arguments then `more`.
fn started_with(
    name: &str,
    profile: HostProfile,
    present: &'static [&'static PresentModule],
    more: &[&str],
) -> (Engine, TestFolder) {
    let folder = TestFolder::new(&format!("t3dd-main-{name}"));
    let mut launch = launch_in(folder.path(), None);
    launch
        .arguments
        .extend(more.iter().map(|argument| (*argument).to_owned()));
    let started = EngineBuilder::new(HostKind::Game, profile)
        .arguments(launch.arguments)
        .modules(present, NO_MODULES, BuildMark(""))
        .start()
        .unwrap_or_else(|error| panic!("the engine starts: {}", crate::error_text(&error)));
    (started, folder)
}

/// Whether the body of the thread of the conductor of `engine`, which runs away from the main
/// thread, ended: its hold of the queue of its end fell.
fn body_ended(engine: &Engine) -> bool {
    match &engine.side {
        EngineSide::Away(away) => matches!(away.alive.try_recv(), Err(TryRecvError::Disconnected)),
        EngineSide::Here(_) => panic!("the conductor runs on a thread of its own"),
    }
}

/// Starts an engine with the module `window` whose loop leaves as `leaving` says, and runs it:
/// the engine, its run, and the folder of the test.
fn ran(name: &str, leaving: Leaving) -> (Engine, Result<ExitReport, EngineError>, TestFolder) {
    PROBE.ready(leaving);
    let (mut engine, folder) = started(name, HostProfile::Development, &WITH_WINDOW);
    assert!(!body_ended(&engine), "{name}: the conductor runs");
    let run = engine.run();
    assert!(
        body_ended(&engine),
        "{name}: the thread of the conductor ended"
    );
    (engine, run, folder)
}

/// The cause of a run that ended well.
fn cause_of(run: Result<ExitReport, EngineError>) -> ExitCause {
    run.unwrap_or_else(|error| panic!("the run ends: {}", crate::error_text(&error)))
        .cause
}

/// With the module `window` on and a profile with a window, the conductor is attached on its own
/// thread, `t3dd-conductor`, and the thread that runs the engine runs the loop the module gave;
/// a loop that stops the engine from a callback of exit is given the hand back once the stop is
/// done, and the run, the stop and the end of the thread follow, nothing left.
#[test]
fn the_main_thread_runs_the_loop_and_the_conductor_its_own_thread() {
    let _alone = ONE_AT_A_TIME.locked();
    let (engine, run, _folder) = ran("loop", Leaving::StopsTheEngine);
    assert!(PROBE.door_found.load(Ordering::SeqCst));
    assert_eq!(cause_of(run), ExitCause::Asked);
    {
        let seen = PROBE.seen.locked();
        assert_eq!(seen.ran_on, Some(std::thread::current().id()));
        assert!(
            seen.conductor_listed,
            "the conductor is attached on t3dd-conductor"
        );
        assert_eq!(seen.ended_by_the_loop, 1);
        assert!(
            seen.ended_at_the_return,
            "stop_and_wait returns once the thread of the conductor ended"
        );
    }
    assert_eq!(PROBE.asked_to_leave.load(Ordering::SeqCst), 1);
    let report = engine.stop();
    assert_eq!(report.cause, ExitCause::Asked);
    let stop = report
        .stop
        .unwrap_or_else(|| panic!("the stop gives its report"));
    assert!(stop.registry_ended_here, "{stop:?}");
    assert!(report.conductor.is_some());
}

/// An engine started on another thread is run by the one it is given to, which runs the loop; an
/// engine whose conductor stays on its thread is given back whole. Fault posed: the loop run by the
/// thread that started the engine → the thread seen is another.
#[test]
fn an_engine_started_elsewhere_runs_its_loop_on_the_thread_it_is_given_to() {
    let _alone = ONE_AT_A_TIME.locked();
    PROBE.ready(Leaving::Alone);
    let started_elsewhere = std::thread::spawn(|| {
        let (engine, folder) = started("given", HostProfile::Development, &WITH_WINDOW);
        (engine.given_to_main().ok(), folder)
    });
    let (engine, _folder) = started_elsewhere
        .join()
        .unwrap_or_else(|_| panic!("the engine starts on its thread"));
    let mut engine = engine.unwrap_or_else(|| panic!("the conductor left the thread"));
    assert_eq!(cause_of(engine.run()), ExitCause::Asked);
    assert_eq!(
        PROBE.seen.locked().ran_on,
        Some(std::thread::current().id())
    );
    assert!(engine.stop().stop.is_some());
    let (here, _folder) = started("kept", HostProfile::Development, &WITHOUT_WINDOW);
    let kept = here
        .given_to_main()
        .err()
        .unwrap_or_else(|| panic!("its conductor stays on its thread"));
    assert!(kept.stop().stop.is_some());
}

/// Waits, woken by `woken` alone, until `reached` gives a value; fails past `LEAVE_BOUND`.
fn once_woken<T>(
    woken: &std::sync::mpsc::Receiver<()>,
    mut reached: impl FnMut() -> Option<T>,
) -> T {
    loop {
        if let Some(value) = reached() {
            return value;
        }
        assert!(
            woken.recv_timeout(LEAVE_BOUND).is_ok(),
            "the main thread is woken within {LEAVE_BOUND:?}"
        );
    }
}

/// An engine served turn by turn: the loop a module gave is handed to the caller, which it is
/// woken for; the stop asked by its end asks the loop to leave; the engine is over once its
/// thread ended, the caller woken by that end; its outcome and its stop are those of a run. A
/// second engine takes its place at once, on the same thread, and a loop that left on a fault
/// gives that fault. Faults posed: no wake as the thread ends → the wait passes its bound; `over`
/// that reads the last word alone → the thread is still listed once; the graphs the stop leaves to
/// the thread attached, not freed as it detaches → the registry is held for good.
#[test]
fn an_engine_is_served_turn_by_turn_and_another_takes_its_place() {
    let _alone = ONE_AT_A_TIME.locked();
    for (name, fails) in [("turns", false), ("turns-next", true)] {
        PROBE.ready(Leaving::WhenAsked);
        let (engine, _folder) = started(name, HostProfile::Development, &WITH_WINDOW);
        let mut engine = engine
            .given_to_main()
            .unwrap_or_else(|_| panic!("the conductor left the thread"));
        let (wakes, woken) = std::sync::mpsc::channel();
        engine.begin(Box::new(move || {
            let _heard = wakes.send(());
        }));
        let run = once_woken(&woken, || engine.take_loop());
        let known: Box<dyn std::any::Any> = run;
        let Ok(probe) = known.downcast::<ProbeLoop>() else {
            panic!("{name}: the loop says its type");
        };
        // Attached as a loop of windows attaches it, until the loop leaves: after the stop.
        let attached = probe
            .scheduler
            .and_then(|handle| handle.scheduler().ok())
            .and_then(|scheduler| {
                scheduler
                    .attach_current_thread(AttachedRole::Main, CoreOccupancy::Sleeping)
                    .ok()
            });
        assert!(attached.is_some(), "{name}: the thread attached");
        assert!(engine.take_loop().is_none(), "{name}: one loop per engine");
        assert!(!engine.over(), "{name}: the engine runs");
        if fails {
            engine.loop_left(Err(EngineError::new(
                t3dd_module::codes::STEP_FAILED,
                t3dd_base::message!("the loop of the test fails"),
            )));
        } else {
            engine.ask_stop();
        }
        let awaited = ENDS_AWAITED.load(Ordering::SeqCst);
        once_woken(&woken, || engine.over().then_some(()));
        assert_eq!(PROBE.asked_to_leave.load(Ordering::SeqCst), 1, "{name}");
        drop(attached);
        assert_eq!(ENDS_AWAITED.load(Ordering::SeqCst), awaited, "{name}");
        match engine.finish_run() {
            Ok(report) => {
                assert!(!fails, "{name}: the fault of the loop is given");
                assert_eq!(report.cause, ExitCause::Asked);
            }
            Err(fault) => {
                assert!(fails, "{name}: {}", crate::error_text(&fault));
                assert_eq!(fault.code.as_str(), "module.step_failed");
            }
        }
        assert_eq!(PROBE.seen.locked().ran_on, None, "{name}: never run here");
        let registry = PROBE.commands.locked().take();
        assert_eq!(
            registry.map(|registry| registry.strong_count()),
            Some(0),
            "{name}: nothing holds the registry of the engine left"
        );
    }
}

/// A stop asked as `engine.stop` asks it, or by the end lent to the loop, which serves on, ends
/// the run of the conductor; the host stops in order while the loop still runs, then the facade
/// asks the loop to leave, and the run returns.
#[test]
fn a_stop_asked_makes_the_loop_leave() {
    let _alone = ONE_AT_A_TIME.locked();
    for leaving in [Leaving::AsksTheStop, Leaving::AsksItsEnd] {
        let (engine, run, _folder) = ran("asked", leaving);
        assert_eq!(cause_of(run), ExitCause::Asked, "{leaving:?}");
        assert_eq!(
            PROBE.asked_to_leave.load(Ordering::SeqCst),
            1,
            "{leaving:?}"
        );
        let report = engine.stop();
        assert!(
            report.stop.is_some() && report.conductor.is_some(),
            "{leaving:?}"
        );
    }
}

/// A stop asked before the run: the loop is not launched when the end came first, or leaves at
/// its start, its request to leave kept; the run returns, nothing left.
#[test]
fn a_stop_asked_before_the_run_ends_the_run() {
    let _alone = ONE_AT_A_TIME.locked();
    PROBE.ready(Leaving::WhenAsked);
    let (mut engine, _folder) = started("before", HostProfile::Development, &WITH_WINDOW);
    PROBE.ask_the_stop();
    assert_eq!(cause_of(engine.run()), ExitCause::Asked);
    assert!(body_ended(&engine), "the thread of the conductor ended");
    assert_eq!(PROBE.asked_to_leave.load(Ordering::SeqCst), 1);
    assert!(engine.stop().stop.is_some());
}

/// A loop that leaves alone — the system ended the program — stops the engine: the run returns
/// once the host stopped and its thread ended.
#[test]
fn a_loop_that_leaves_alone_stops_the_engine() {
    let _alone = ONE_AT_A_TIME.locked();
    let (mut engine, run, _folder) = ran("alone", Leaving::Alone);
    assert_eq!(cause_of(run), ExitCause::Asked);
    // A run after the end gives the cause again, and runs nothing.
    assert_eq!(cause_of(engine.run()), ExitCause::Asked);
    assert!(engine.stop().stop.is_some());
}

/// A loop that leaves on a fault stops the engine; the run, which ended well, gives the fault of
/// the loop, and the exit says a failure.
#[test]
fn a_loop_that_fails_fails_the_run() {
    let _alone = ONE_AT_A_TIME.locked();
    let (engine, run, _folder) = ran("fails", Leaving::Fails);
    let fault = run
        .err()
        .unwrap_or_else(|| panic!("the run gives the fault"));
    assert_eq!(fault.code.as_str(), "module.step_failed");
    let report = engine.stop();
    assert_eq!(report.cause, ExitCause::LoopFailed);
    assert_eq!(report.exit_code(), std::process::ExitCode::FAILURE);
    assert!(report.stop.is_some());
}

/// A loop that panics on the main thread stops the engine before the panic goes on: the run
/// gives the panic back, the thread of the conductor has ended, and a second engine starts.
#[test]
fn a_panic_of_the_loop_gives_the_hand_back() {
    let _alone = ONE_AT_A_TIME.locked();
    PROBE.ready(Leaving::Panics);
    let (mut engine, _folder) = started("loop-panic", HostProfile::Development, &WITH_WINDOW);
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.run()));
    assert!(unwound.is_err(), "the panic of the loop goes on");
    assert!(body_ended(&engine), "the thread of the conductor ended");
    assert!(engine.stop().stop.is_some());
    PROBE.ready(Leaving::Alone);
    let (second, _second_folder) = started("loop-after", HostProfile::Development, &WITH_WINDOW);
    assert!(second.stop().stop.is_some());
}

/// A panic of the thread of the conductor asks the loop to leave: the run gives
/// `engine.conductor_panicked`, the stop says the panic, the thread ended, and a second engine
/// starts in the process.
#[test]
fn a_panic_of_the_conductor_makes_the_loop_leave() {
    let _alone = ONE_AT_A_TIME.locked();
    // The panic armed for this test alone: lowered as the guard falls, the test failed or not,
    // so that no later test inherits it.
    let armed = Lift::holding(&PANIC_ON_RUN);
    let (engine, run, _folder) = ran("panic", Leaving::WhenAsked);
    drop(armed);
    let refused = run
        .err()
        .unwrap_or_else(|| panic!("the run says the panic"));
    assert_eq!(refused.code.as_str(), "engine.conductor_panicked");
    assert_eq!(PROBE.asked_to_leave.load(Ordering::SeqCst), 1);
    let report = engine.stop();
    assert_eq!(report.cause, ExitCause::StoppedOnPanic);
    assert_eq!(report.exit_code(), std::process::ExitCode::FAILURE);
    PROBE.ready(Leaving::Alone);
    let (second, _second_folder) = started("after", HostProfile::Development, &WITH_WINDOW);
    assert!(second.stop().stop.is_some());
}

/// An engine whose conductor runs away, dropped without a run, stops in order: its loop never
/// runs, is asked to leave, and a second engine starts.
#[test]
fn an_engine_away_dropped_without_a_run_stops_in_order() {
    let _alone = ONE_AT_A_TIME.locked();
    PROBE.ready(Leaving::Alone);
    let (engine, _folder) = started("dropped", HostProfile::Development, &WITH_WINDOW);
    let words = LAST_WORDS.load(Ordering::SeqCst);
    drop(engine);
    assert_eq!(
        LAST_WORDS.load(Ordering::SeqCst),
        words + 1,
        "the thread of the conductor ended before the drop returned"
    );
    assert_eq!(PROBE.seen.locked().ran_on, None);
    assert_eq!(PROBE.asked_to_leave.load(Ordering::SeqCst), 1);
    let (second, _second_folder) = started("again", HostProfile::Development, &WITH_WINDOW);
    assert!(second.stop().stop.is_some());
}

/// Without the module `window`, with it off at the start, or in a profile without a window, the
/// conductor stays on the thread that starts the engine, and no door is published.
#[test]
fn without_a_window_the_conductor_stays_on_the_calling_thread() {
    let _alone = ONE_AT_A_TIME.locked();
    let cases: [(&str, HostProfile, &'static [&'static PresentModule]); 3] = [
        ("headless", HostProfile::Headless, &WITH_WINDOW),
        ("off", HostProfile::Development, &WITH_WINDOW_OFF),
        ("none", HostProfile::Development, &WITHOUT_WINDOW),
    ];
    for (name, profile, present) in cases {
        PROBE.ready(Leaving::Alone);
        let (engine, _folder) = started(name, profile, present);
        assert!(
            matches!(engine.side, EngineSide::Here(_)),
            "{name}: the conductor stays here"
        );
        assert!(!PROBE.door_found.load(Ordering::SeqCst), "{name}: no door");
        assert!(engine.stop().stop.is_some(), "{name}");
    }
}

/// The stop of the conductor is asked only while a run ordered has not ended: a stop without a
/// run only orders it, so that the stop plays the tasks of the service left (only a run spends a
/// request, `FrameConductor::play_service_left` reads it), and the end lent to the loop asks
/// nothing once the run ended. A host with a module always has a worker of the service (its
/// preparation is a blocking task): the play without one is not reached here, the request is
/// counted instead.
#[test]
fn the_stop_is_asked_only_while_a_run_goes_on() {
    let _alone = ONE_AT_A_TIME.locked();
    PROBE.ready(Leaving::Alone);
    let (engine, _folder) = started("no-run", HostProfile::Development, &WITH_WINDOW);
    let requests = STOP_REQUESTS.load(Ordering::SeqCst);
    assert!(engine.stop().stop.is_some());
    assert_eq!(
        STOP_REQUESTS.load(Ordering::SeqCst),
        requests,
        "a stop without a run asks no stop of the conductor"
    );
    let (engine, run, _folder) = ran("asked-late", Leaving::AsksItsEndTwice);
    assert_eq!(cause_of(run), ExitCause::Asked);
    assert_eq!(
        STOP_REQUESTS.load(Ordering::SeqCst),
        requests + 1,
        "the loop's second request, after the run ended, asks nothing"
    );
    assert!(engine.stop().stop.is_some());
}
