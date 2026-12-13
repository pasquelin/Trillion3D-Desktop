//! The threads of a module after its stop (docs/design/core.md §3.7): every thread still alive
//! is watched; one that ends within the time its module gives it — `stop_wait` plus the margin
//! `module.thread_stop_grace_ms` — is never counted; one that outlives it is said once; a
//! switch-on of the module waits for the threads of its earlier lives, and fails past that
//! time. The host never waits for a thread, and a stop allocates nothing while its room
//! suffices.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;
use t3dd_base::test_support::{Lift, Outcome, held_until};

use super::common::{
    Heard, ask, behind, closed, commands, grace_service, head_of, history, long_grace_ms,
    open_thread, past, place, prepared_host_with, present, result, said_host, scheduler, serve,
    serve_until_with, serve_with, short_grace_ms, until, values, world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, TrackId};
use t3dd_command::Registry;
use t3dd_module::commands::HostStatus;
use t3dd_module::{
    ChangeCause, LeftOver, ModuleDeclarations, ModuleDefinition, ModuleHostValues, ModuleState,
    PrepareContext, PreparedModule, PresentModule, RunningModule, ServeReport, ServiceContext,
    StartOutput, StopContext, codes,
};
use t3dd_reflect::Reflect;
use t3dd_settings::Settings;
use t3dd_settings::commands::SettingsService;
use t3dd_tasks::ThreadWatch;

/// The settings of the lingering modules of the tests.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "linger.settings", version = 1, default)]
#[settings(domain = "linger", group = none)]
pub struct LingerSettings {
    /// How long the threads of the module may take to end after its stop.
    #[reflect(range(1..=600000), unit = "ms")]
    #[setting(default = 600000, machine = none, origin = "reasoning: a test; far longer than a test",
              sources = "project, session", writer = author, takes_effect = next_boundary)]
    pub wait_ms: u32,
}

/// What one lingering module of the tests sees and is told.
struct Lingers {
    /// Its preparations.
    prepared: AtomicUsize,
    /// Whether the threads of its lives may end, once their channel closed.
    release: AtomicBool,
    /// The ends of its threads, released.
    ended: AtomicUsize,
    /// The ends of its threads at the bound of their wait, never released: every test that
    /// waits for an end asserts none.
    unreleased: AtomicUsize,
    /// A watch of the thread its last preparation started: what the host reads of it.
    last: Mutex<Option<ThreadWatch>>,
    /// The threads of its earlier lives still running, as its last preparation read them.
    earlier_alive: AtomicU32,
}

impl Lingers {
    const fn new() -> Self {
        Self {
            prepared: AtomicUsize::new(0),
            release: AtomicBool::new(false),
            ended: AtomicUsize::new(0),
            unreleased: AtomicUsize::new(0),
            last: Mutex::new(None),
            earlier_alive: AtomicU32::new(0),
        }
    }

    /// Whether the thread its last preparation started finished, as the host reads it.
    fn last_finished(&self) -> bool {
        self.last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(ThreadWatch::is_finished)
    }

    fn prepared(&self) -> usize {
        self.prepared.load(Ordering::Relaxed)
    }

    /// The guard of a test that lets the threads of its lives end as it falls, the test failed
    /// or not.
    fn let_go(&'static self) -> Lift<'static> {
        Lift::releasing(&self.release)
    }
}

/// A module whose preparation starts a thread that never reads its stop: it ends once the
/// channel its module holds closed — as the module drops, at its stop — and the test released
/// it. Its time to end
/// is `linger.wait_ms` under `stop_wait`, the margin alone otherwise. Under `trim_panics`, its
/// trim panics.
struct Lingering {
    seen: &'static Lingers,
    stop_wait: bool,
    trim_panics: bool,
}

impl ModuleDefinition for Lingering {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            if self.stop_wait {
                declared.settings(LingerSettings::DECL);
                declared.stop_wait("linger.wait_ms");
            }
        })
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let seen = self.seen;
        seen.prepared.fetch_add(1, Ordering::Relaxed);
        seen.earlier_alive
            .store(context.opener().earlier_threads_alive(), Ordering::Relaxed);
        let closed = Arc::new(AtomicBool::new(false));
        let watched = Arc::clone(&closed);
        let thread = open_thread(
            context.opener(),
            "test-linger",
            Box::new(move |_thread| {
                // Never its stop: the test, then the end of its channel; an end at the bound
                // counted apart.
                held_until(&seen.release);
                let released = seen.release.load(Ordering::Acquire)
                    && until(|| watched.load(Ordering::Acquire));
                let count = if released {
                    &seen.ended
                } else {
                    &seen.unreleased
                };
                count.fetch_add(1, Ordering::Relaxed);
            }),
        )?;
        *seen.last.lock().unwrap_or_else(PoisonError::into_inner) = Some(thread.watch());
        Ok(Box::new(Holding {
            closed,
            trim_panics: self.trim_panics,
        }))
    }
}

/// A lingering module prepared, then running: the channel of its thread, open while it
/// lives, closed as it drops — a flag, so that closing it allocates nothing —; under
/// `trim_panics`, its trim panics.
struct Holding {
    closed: Arc<AtomicBool>,
    trim_panics: bool,
}

impl Drop for Holding {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
    }
}

impl PreparedModule for Holding {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Holding {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {
        assert!(!self.trim_panics, "the trim panics on purpose");
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// The settings service of the lingering modules, the margin `grace_ms`.
fn service(grace_ms: u64) -> Outcome<SettingsService> {
    grace_service(grace_ms, &[("linger", LingerSettings::DECL)])
}

/// Fixed (format): the kind `module.stop_left_over` says of a thread that outlived its stop.
const THREAD_OUTLIVED: &str = "thread_outlived_stop";

/// The threads of stopped modules the host watches, as `module.status` says.
fn watched(commands: &Registry) -> Outcome<u32> {
    let status: HostStatus = result(commands, "module.status", "{}")?;
    Ok(status.threads_watched)
}

/// The threads said to outlive their stop, from the events `module.stop_left_over` heard.
fn outlived(heard: &mut Heard, commands: &Registry) -> u64 {
    heard
        .said(commands)
        .iter()
        .filter(|(_, words)| words[2] == head_of(THREAD_OUTLIVED))
        .map(|(_, words)| words[3])
        .sum()
}

static CLOSED_SEEN: Lingers = Lingers::new();
static CLOSED: Lingering = Lingering {
    seen: &CLOSED_SEEN,
    stop_wait: false,
    trim_panics: false,
};
static P_CLOSED: PresentModule = present("closed", &[], &CLOSED);

/// A thread that ends only after its stop, once its module closed its channel, is watched
/// while it runs and leaves the watch when it ends, never counted.
#[test]
fn a_thread_ending_after_its_channel_closes_is_not_counted() -> Outcome {
    let scheduler = scheduler()?;
    let let_go = CLOSED_SEEN.let_go();
    let (mut host, commands) = said_host(&[&P_CLOSED], true, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.stop_left_over"])?;
    let mut service = service(long_grace_ms()?)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        "closed",
        ModuleState::On
    ));
    ask(&host, "closed", false, 2)?;
    assert_eq!(serve_with(&mut host, &mut ctx, &mut service).stopped, 1);
    assert_eq!(watched(&commands)?, 1, "the thread outlives the stop");
    drop(let_go);
    assert!(until(|| {
        serve_with(&mut host, &mut ctx, &mut service);
        watched(&commands).is_ok_and(|count| count == 0)
    }));
    assert_eq!(CLOSED_SEEN.ended.load(Ordering::Relaxed), 1);
    assert_eq!(CLOSED_SEEN.unreleased.load(Ordering::Relaxed), 0);
    assert_eq!(outlived(&mut heard, &commands), 0);
    scheduler.stop();
    drop(commands);
    drop(service);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static EXTENDED_SEEN: Lingers = Lingers::new();
static EXTENDED: Lingering = Lingering {
    seen: &EXTENDED_SEEN,
    stop_wait: true,
    trim_panics: false,
};
static P_EXTENDED: PresentModule = present("linger", &[], &EXTENDED);

/// The service points the tests serve once a thread is past a time, to see it said or not.
const SERVICE_POINTS_PAST: usize = 3;

/// The time a module gives its threads by `stop_wait` adds to the margin: past the margin
/// alone, a thread of a module whose own time has not passed is still watched, not counted.
#[test]
fn stop_wait_extends_the_grace() -> Outcome {
    let scheduler = scheduler()?;
    let let_go = EXTENDED_SEEN.let_go();
    let (mut host, commands) = said_host(&[&P_EXTENDED], true, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.stop_left_over"])?;
    let grace_ms = short_grace_ms()?;
    let mut service = service(grace_ms)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        "linger",
        ModuleState::On
    ));
    ask(&host, "linger", false, 3)?;
    assert_eq!(serve_with(&mut host, &mut ctx, &mut service).stopped, 1);
    let stopped = Instant::now();
    assert!(past(stopped, grace_ms));
    for _ in 0..SERVICE_POINTS_PAST {
        serve_with(&mut host, &mut ctx, &mut service);
    }
    assert_eq!(watched(&commands)?, 1);
    assert_eq!(outlived(&mut heard, &commands), 0);
    drop(let_go);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    drop(service);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static OUTLIVING_SEEN: Lingers = Lingers::new();
static OUTLIVING: Lingering = Lingering {
    seen: &OUTLIVING_SEEN,
    stop_wait: false,
    trim_panics: false,
};
static P_OUTLIVING: PresentModule = present("outliving", &[], &OUTLIVING);

/// A thread still alive past the margin the launch gave is said once, with its module, and
/// leaves the watch: the next service points say nothing more.
#[test]
fn a_thread_outliving_its_grace_is_said_once() -> Outcome {
    let scheduler = scheduler()?;
    let let_go = OUTLIVING_SEEN.let_go();
    let (mut host, commands) = said_host(&[&P_OUTLIVING], true, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.stop_left_over"])?;
    let grace_ms = short_grace_ms()?;
    let mut service = service(grace_ms)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        "outliving",
        ModuleState::On
    ));
    ask(&host, "outliving", false, 4)?;
    assert_eq!(serve_with(&mut host, &mut ctx, &mut service).stopped, 1);
    let stopped = Instant::now();
    assert!(past(stopped, grace_ms));
    for _ in 0..SERVICE_POINTS_PAST {
        serve_with(&mut host, &mut ctx, &mut service);
    }
    let place = place(&host, "outliving")?;
    let said: Vec<[u64; 3]> = heard
        .said(&commands)
        .iter()
        .map(|(_, words)| [words[0], words[2], words[3]])
        .collect();
    assert_eq!(
        said,
        [[place, head_of(THREAD_OUTLIVED), 1]],
        "said once, with its module, its kind and its count"
    );
    assert_eq!(watched(&commands)?, 0);
    drop(let_go);
    scheduler.stop();
    drop(commands);
    drop(service);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static PANICKED_SEEN: Lingers = Lingers::new();
static PANICKED: Lingering = Lingering {
    seen: &PANICKED_SEEN,
    stop_wait: false,
    trim_panics: true,
};
static P_PANICKED: PresentModule = present("panicked_linger", &[], &PANICKED);

/// A module whose trim panics, its panic the first stop of the session, gives its thread the
/// margin in force — a short one —, not the margin the host started with: past it, the thread
/// is said once to outlive its stop.
#[test]
fn a_panic_gives_its_threads_the_grace_in_force() -> Outcome {
    let scheduler = scheduler()?;
    let let_go = PANICKED_SEEN.let_go();
    let (mut host, commands) = said_host(&[&P_PANICKED], true, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.stop_left_over"])?;
    let grace_ms = short_grace_ms()?;
    let mut service = service(grace_ms)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        "panicked_linger",
        ModuleState::On
    ));
    let mut trimmed = TrimReport::new();
    host.trim(TrimScope::All, &mut trimmed, None);
    assert_eq!(serve_with(&mut host, &mut ctx, &mut service).failed, 1);
    let stopped = Instant::now();
    assert!(past(stopped, grace_ms));
    for _ in 0..SERVICE_POINTS_PAST {
        serve_with(&mut host, &mut ctx, &mut service);
    }
    assert_eq!(outlived(&mut heard, &commands), 1);
    drop(let_go);
    scheduler.stop();
    drop(commands);
    drop(service);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static RESTART_SEEN: Lingers = Lingers::new();
static RESTART: Lingering = Lingering {
    seen: &RESTART_SEEN,
    stop_wait: false,
    trim_panics: false,
};
static P_RESTART: PresentModule = present("restart", &[], &RESTART);

/// A module switched on again while a thread of its earlier life runs is not prepared, and
/// keeps node S3 at work; the thread ends, and the module is prepared and runs.
#[test]
fn a_restart_sees_the_earlier_thread_end() -> Outcome {
    let scheduler = scheduler()?;
    let let_go = RESTART_SEEN.let_go();
    let (mut host, commands) = said_host(&[&P_RESTART], true, &scheduler)?;
    let mut service = service(long_grace_ms()?)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        "restart",
        ModuleState::On
    ));
    ask(&host, "restart", false, 5)?;
    assert_eq!(serve_with(&mut host, &mut ctx, &mut service).stopped, 1);
    ask(&host, "restart", true, 6)?;
    for _ in 0..SERVICE_POINTS_PAST {
        serve_with(&mut host, &mut ctx, &mut service);
        assert_eq!(
            host.board().state_of("restart"),
            Some(ModuleState::Starting)
        );
        // Looked at again at a due of the host, never by the word of demand at each pass.
        assert!(
            host.service_due().is_some() && !host.board().pending(),
            "the wait for a thread is looked at again at a due"
        );
    }
    // A preparation posted by these passes would have run before this job.
    assert!(behind(&scheduler)?);
    assert_eq!(
        RESTART_SEEN.prepared(),
        1,
        "prepared while its earlier thread runs"
    );
    drop(let_go);
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        "restart",
        ModuleState::On
    ));
    assert_eq!(RESTART_SEEN.prepared(), 2);
    assert_eq!(watched(&commands)?, 0);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    drop(service);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static LATE_SEEN: Lingers = Lingers::new();
static LATE: Lingering = Lingering {
    seen: &LATE_SEEN,
    stop_wait: false,
    trim_panics: false,
};
static P_LATE: PresentModule = present("late_restart", &[], &LATE);

/// The invocation that asks the late module on again.
const LATE_INVOCATION: u64 = 8;

/// A module switched on again while a thread of its earlier life outlives its time fails its
/// switch-on: `module.start_failed` says the invocation and `module.earlier_thread_alive`,
/// and the module stays off, never prepared again.
#[test]
fn a_restart_past_its_delay_fails() -> Outcome {
    let scheduler = scheduler()?;
    let let_go = LATE_SEEN.let_go();
    let (mut host, commands) = said_host(&[&P_LATE], true, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.start_failed"])?;
    let grace_ms = short_grace_ms()?;
    let mut service = service(grace_ms)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        "late_restart",
        ModuleState::On
    ));
    ask(&host, "late_restart", false, LATE_INVOCATION - 1)?;
    assert_eq!(serve_with(&mut host, &mut ctx, &mut service).stopped, 1);
    let stopped = Instant::now();
    assert!(past(stopped, grace_ms));
    ask(&host, "late_restart", true, LATE_INVOCATION)?;
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(report.failed, 1, "{report:?}");
    assert_eq!(
        host.board().state_of("late_restart"),
        Some(ModuleState::Off)
    );
    assert_eq!(LATE_SEEN.prepared(), 1);
    let place = place(&host, "late_restart")?;
    let said: Vec<[u64; 4]> = heard
        .said(&commands)
        .iter()
        .map(|(_, words)| [words[0], words[1], words[2], words[3]])
        .collect();
    assert_eq!(
        said,
        [[
            place,
            head_of("late_restart"),
            LATE_INVOCATION,
            head_of(codes::EARLIER_THREAD_ALIVE.as_str())
        ]]
    );
    drop(let_go);
    scheduler.stop();
    drop(commands);
    drop(service);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static QUIET_SEEN: Lingers = Lingers::new();
static QUIET: Lingering = Lingering {
    seen: &QUIET_SEEN,
    stop_wait: false,
    trim_panics: false,
};
static P_QUIET: PresentModule = present("quiet_stop", &[], &QUIET);

/// A stop at node S3 whose thread outlives it allocates nothing, the stop said by its event:
/// the watch of the thread goes in the room the host reserved.
#[test]
fn a_stop_with_living_threads_allocates_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let let_go = QUIET_SEEN.let_go();
    let (mut host, commands) = said_host(&[&P_QUIET], true, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.stopped"])?;
    let mut service = service(long_grace_ms()?)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        "quiet_stop",
        ModuleState::On
    ));
    ask(&host, "quiet_stop", false, 9)?;
    let mut report = ServeReport::default();
    let counted = allocation_counter::measure(|| {
        report = serve_with(&mut host, &mut ctx, &mut service);
    });
    assert_eq!(report.stopped, 1, "{report:?}");
    assert_eq!(
        QUIET_SEEN.ended.load(Ordering::Relaxed),
        0,
        "the thread outlives the stop"
    );
    assert_eq!(counted.count_total, 0, "{counted:?}");
    assert_eq!(heard.said(&commands).len(), 1, "the stop is said");
    assert_eq!(watched(&commands)?, 1, "its thread is watched");
    drop(let_go);
    scheduler.stop();
    drop(commands);
    drop(service);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// What the stalling module of the tests sees and is told.
struct Stalls {
    /// Whether its preparation opened its thread.
    opened: AtomicBool,
    /// Whether its preparation may end.
    go: AtomicBool,
    /// Whether its thread was asked to stop.
    stop_seen: AtomicBool,
    /// Whether its thread may end.
    release: AtomicBool,
    /// The drops of the value its preparation gave.
    dropped: AtomicUsize,
}

/// The value the stalling module prepared: it counts its drop.
struct Stalled {
    seen: &'static Stalls,
}

impl Drop for Stalled {
    fn drop(&mut self) {
        self.seen.dropped.fetch_add(1, Ordering::Relaxed);
    }
}

impl PreparedModule for Stalled {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Stalled {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// A module whose preparation opens a thread, then waits for the test: the stop of the host
/// comes while it prepares.
struct Stalling {
    seen: &'static Stalls,
}

impl ModuleDefinition for Stalling {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let seen = self.seen;
        let thread = open_thread(
            context.opener(),
            "test-stalling",
            Box::new(move |thread| {
                // Its stop asked, noted; then held until the test lets it end.
                if until(|| thread.should_stop() || seen.release.load(Ordering::Acquire))
                    && thread.should_stop()
                {
                    seen.stop_seen.store(true, Ordering::Release);
                }
                held_until(&seen.release);
            }),
        )?;
        drop(thread);
        seen.opened.store(true, Ordering::Release);
        held_until(&seen.go);
        Ok(Box::new(Stalled { seen }))
    }
}

static STALLS: Stalls = Stalls {
    opened: AtomicBool::new(false),
    go: AtomicBool::new(false),
    stop_seen: AtomicBool::new(false),
    release: AtomicBool::new(false),
    dropped: AtomicUsize::new(0),
};
static STALLING: Stalling = Stalling { seen: &STALLS };
static P_STALLING: PresentModule = present("stalling", &[], &STALLING);

/// The invocation that asks the stalling module on.
const STALLING_INVOCATION: u64 = 51;

/// The stop of the host while a module prepares closes its life: its switch-on is said
/// cancelled for the stop of the host, the thread its preparation opened is asked to stop and
/// watched, and the outcome that comes later drops — the value prepared with it —, recording
/// nothing more.
#[test]
fn stop_all_during_a_preparation_closes_its_life() -> Outcome {
    let scheduler = scheduler()?;
    // Raised as they fall, the test failed or not, before the scheduler: the preparation ends,
    // then its thread.
    let release = Lift::releasing(&STALLS.release);
    let go = Lift::releasing(&STALLS.go);
    let (mut host, commands) = said_host(&[&P_STALLING], false, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.start_failed"])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "stalling", true, STALLING_INVOCATION)?;
    serve(&mut host, &mut ctx);
    assert!(until(|| STALLS.opened.load(Ordering::Acquire)));
    let left = host.stop_all(&mut ctx, ChangeCause::HostStop);
    assert_eq!(left, LeftOver::default(), "nothing was installed");
    assert_eq!(host.board().state_of("stalling"), Some(ModuleState::Off));
    let place = place(&host, "stalling")?;
    let said: Vec<[u64; 4]> = heard
        .said(&commands)
        .iter()
        .map(|(_, words)| [words[0], words[1], words[2], words[3]])
        .collect();
    assert_eq!(
        said,
        [[
            place,
            head_of("stalling"),
            STALLING_INVOCATION,
            head_of(codes::START_CANCELLED.as_str())
        ]]
    );
    assert_eq!(history(&host), [(0, ChangeCause::HostStop)]);
    assert_eq!(watched(&commands)?, 1, "its thread is watched");
    assert!(until(|| STALLS.stop_seen.load(Ordering::Acquire)));
    // The preparation ends on the one worker of service: its outcome is given before this job
    // runs, and the next pass takes it.
    drop(go);
    assert!(behind(&scheduler)?);
    serve(&mut host, &mut ctx);
    assert!(!host.board().pending(), "the late outcome is taken");
    assert_eq!(STALLS.dropped.load(Ordering::Relaxed), 1, "the value drops");
    assert_eq!(host.board().state_of("stalling"), Some(ModuleState::Off));
    assert_eq!(history(&host), [(0, ChangeCause::HostStop)]);
    drop(release);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static FIRST_SEEN: Lingers = Lingers::new();
static FIRST: Lingering = Lingering {
    seen: &FIRST_SEEN,
    stop_wait: false,
    trim_panics: false,
};
static P_FIRST: PresentModule = present("first_stop", &[], &FIRST);
static SECOND_SEEN: Lingers = Lingers::new();
static SECOND: Lingering = Lingering {
    seen: &SECOND_SEEN,
    stop_wait: false,
    trim_panics: false,
};
static P_SECOND: PresentModule = present("second_stop", &[], &SECOND);

/// A second stop, once the thread of the first ended, allocates nothing either: the watch of
/// the thread that ended leaves the list before the watch of the new one comes, in a room
/// reserved for one thread.
#[test]
fn a_second_stop_after_the_first_threads_ended_allocates_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let second_go = SECOND_SEEN.let_go();
    let first_go = FIRST_SEEN.let_go();
    let commands = commands()?;
    let one_thread = ModuleHostValues {
        max_dedicated_threads: 1,
        ..values()
    };
    let mut host = prepared_host_with(
        &[&P_FIRST, &P_SECOND],
        true,
        &scheduler,
        &commands,
        one_thread,
    )?;
    let mut service = service(long_grace_ms()?)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        "second_stop",
        ModuleState::On
    ));
    ask(&host, "first_stop", false, 91)?;
    assert_eq!(serve_with(&mut host, &mut ctx, &mut service).stopped, 1);
    drop(first_go);
    // Ended as the host reads it, its watch still in the list: the body counts its end before
    // it returns.
    assert!(until(|| FIRST_SEEN.last_finished()));
    ask(&host, "second_stop", false, 92)?;
    let mut report = ServeReport::default();
    let counted = allocation_counter::measure(|| {
        report = serve_with(&mut host, &mut ctx, &mut service);
    });
    assert_eq!(report.stopped, 1, "{report:?}");
    assert_eq!(counted.count_total, 0, "{counted:?}");
    drop(second_go);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static AGAIN_SEEN: Lingers = Lingers::new();
static AGAIN: Lingering = Lingering {
    seen: &AGAIN_SEEN,
    stop_wait: false,
    trim_panics: false,
};
static P_AGAIN: PresentModule = present("again_after_outlived", &[], &AGAIN);

/// A module switched on again once the thread of its earlier life outlived its time, was said
/// and left the watch: its preparation runs while that thread still runs, and reads it among
/// the threads of its earlier lives (`ModuleOpener::earlier_threads_alive`); its first
/// preparation read none.
#[test]
fn a_preparation_reads_the_threads_of_earlier_lives_still_alive() -> Outcome {
    let scheduler = scheduler()?;
    let let_go = AGAIN_SEEN.let_go();
    let (mut host, commands) = said_host(&[&P_AGAIN], true, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.stop_left_over"])?;
    let grace_ms = short_grace_ms()?;
    let mut service = service(grace_ms)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        "again_after_outlived",
        ModuleState::On
    ));
    assert_eq!(AGAIN_SEEN.earlier_alive.load(Ordering::Relaxed), 0);
    ask(&host, "again_after_outlived", false, 61)?;
    assert_eq!(serve_with(&mut host, &mut ctx, &mut service).stopped, 1);
    let stopped = Instant::now();
    assert!(past(stopped, grace_ms));
    for _ in 0..SERVICE_POINTS_PAST {
        serve_with(&mut host, &mut ctx, &mut service);
    }
    assert_eq!(outlived(&mut heard, &commands), 1, "the thread is said");
    assert_eq!(watched(&commands)?, 0, "and left the watch");
    ask(&host, "again_after_outlived", true, 62)?;
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        "again_after_outlived",
        ModuleState::On
    ));
    assert_eq!(AGAIN_SEEN.prepared(), 2);
    assert_eq!(
        AGAIN_SEEN.earlier_alive.load(Ordering::Relaxed),
        1,
        "the second preparation reads the thread of the first life"
    );
    drop(let_go);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    drop(service);
    assert!(closed(host), "the host kept its board");
    Ok(())
}
