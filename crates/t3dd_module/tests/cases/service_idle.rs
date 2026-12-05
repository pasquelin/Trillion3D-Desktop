//! The host of the modules never keeps the conductor at work for nothing
//! (`docs/design/core.md` amendment 31): a due of service given already passed is served once
//! per gap (`module.service_min_gap_us`), counted and said once; a due to come is kept as it
//! is; a switch-on that waits for a thread of an earlier life or for an offer held is looked at
//! again at a due of the host (`module.start_wait_look_us`), never by the word of demand at
//! each pass. Each test has a fixed bound.

use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::common::{
    KeptOpener, Outcome, TRACK, ask, closed, commands, grace_service, install_launch,
    journal_lines_after, long_grace_ms, open_thread, prepared_host, present, result, said_host,
    scheduler, serve, serve_until_with, serve_with, short_grace_ms, switch_and_serve_with, world,
};
use super::offers::{Keeps, Offerer, Seen, Taker};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, MonotonicClock, NanoDuration, Nanos};
use t3dd_module::commands::HostStatus;
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, PrepareContext, PreparedModule,
    PresentModule, RunningModule, ServeReport, ServiceContext, StartOutput, StopContext,
};
use t3dd_settings::commands::SettingsService;

/// Fixed (structure): the nominal step of the main track the tests give the host, at 120 steps
/// per second: the default of its gaps.
const STEP: NanoDuration = NanoDuration(8_333_334);

/// Fixed (structure): how long the test of a due passed serves its module.
const SERVED_FOR: Duration = Duration::from_millis(200);

/// What a module of the tests that gives dues counts: its services, the clock of its last
/// preparation, and the due it gave last, plus one (0: none).
struct DueCount {
    served: AtomicUsize,
    opener: KeptOpener,
    clock: Mutex<Option<MonotonicClock>>,
    last_due: AtomicU64,
}

impl DueCount {
    const fn new() -> Self {
        Self {
            served: AtomicUsize::new(0),
            opener: KeptOpener::new(),
            clock: Mutex::new(None),
            last_due: AtomicU64::new(0),
        }
    }

    fn served(&self) -> usize {
        self.served.load(Ordering::Relaxed)
    }

    fn last_due(&self) -> Option<Nanos> {
        self.last_due
            .load(Ordering::Relaxed)
            .checked_sub(1)
            .map(Nanos)
    }
}

/// A module whose `serve` gives a due: the instant 0 of the clock (`delay` `None`), or `delay`
/// after the instant it is served.
struct Dated {
    seen: &'static DueCount,
    delay: Option<NanoDuration>,
}

impl ModuleDefinition for Dated {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        self.seen.opener.keep(context.opener());
        let clock = context.clock();
        *self
            .seen
            .clock
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(clock);
        Ok(Box::new(DatedRunning {
            seen: self.seen,
            delay: self.delay,
            clock,
            due: None,
        }))
    }
}

/// The dated module prepared, then running.
struct DatedRunning {
    seen: &'static DueCount,
    delay: Option<NanoDuration>,
    clock: MonotonicClock,
    due: Option<Nanos>,
}

impl PreparedModule for DatedRunning {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for DatedRunning {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        self.seen.served.fetch_add(1, Ordering::Relaxed);
        let due = self.delay.map_or(Nanos(0), |delay| {
            Nanos(self.clock.now().0.saturating_add(delay.0))
        });
        self.due = Some(due);
        self.seen
            .last_due
            .store(due.0.saturating_add(1), Ordering::Relaxed);
    }

    fn service_due(&self) -> Option<Nanos> {
        self.due
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static PAST_SEEN: DueCount = DueCount::new();
static PAST: Dated = Dated {
    seen: &PAST_SEEN,
    delay: None,
};
static P_PAST: PresentModule = present("due_in_past", &[], &PAST);

/// A module that always gives the instant 0 as its due, served for 200 ms by a loop that
/// serves as soon as the host holds a due passed: one service per gap at most (a step of the
/// main track by default), never one per pass; `module.status` counts the dues in the past; the
/// journal says it once.
#[test]
fn a_due_in_the_past_is_served_once_per_gap() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_PAST], true, &scheduler)?;
    host.set_main_step(STEP);
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let after = t3dd_journal::newest_sequence();
    let opener = PAST_SEEN.opener.take()?;
    opener.request_service();
    let began = Instant::now();
    while began.elapsed() < SERVED_FOR {
        serve(&mut host, &mut ctx);
    }
    let gaps = SERVED_FOR.as_nanos() / u128::from(STEP.0);
    let most = usize::try_from(gaps).unwrap_or(usize::MAX) + 2;
    let served = PAST_SEEN.served();
    assert!(
        served <= most,
        "{} services in {SERVED_FOR:?}, at most {most}",
        served
    );
    let status: HostStatus = result(&commands, "module.status", "{}")?;
    let counted: u64 = status.dues_in_past.iter().map(|entry| entry.count).sum();
    assert!(counted >= 1, "{status:?}");
    assert_eq!(
        journal_lines_after(after, "the module due_in_past gave a due of service")?,
        1
    );
    drop(opener);
    host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static SOON_SEEN: DueCount = DueCount::new();
static SOON: Dated = Dated {
    seen: &SOON_SEEN,
    delay: Some(NanoDuration(1_000_000)),
};
static P_SOON: PresentModule = present("due_soon", &[], &SOON);

/// A due given 1 ms after the service, nearer than the gap, is kept as it is: the module is
/// served at its instant, never one gap later.
#[test]
fn a_due_still_to_come_is_kept() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_SOON], true, &scheduler, &commands)?;
    host.set_main_step(STEP);
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let opener = SOON_SEEN.opener.take()?;
    opener.request_service();
    assert_eq!(serve(&mut host, &mut ctx).served, 1);
    let due = SOON_SEEN.last_due().ok_or("the service gave a due")?;
    assert_eq!(host.service_due(), Some(due), "kept as the module gave it");
    drop(opener);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// Serves `host` as the conductor would, until `done` or `bound` passed: at once while the word
/// of demand is raised, otherwise one step later while the host holds a due (its due is never
/// further than its look), otherwise not at all. The passes served.
fn conduct(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    service: &mut SettingsService,
    bound: Duration,
    done: &mut dyn FnMut(&ModuleHost, &ServeReport) -> bool,
) -> usize {
    let began = Instant::now();
    let mut passes = 0;
    while began.elapsed() < bound {
        if !host.board().pending() {
            if host.service_due().is_none() {
                // Nothing wakes the conductor yet: no lot.
                std::thread::sleep(Duration::from_micros(200));
                continue;
            }
            std::thread::sleep(Duration::from_nanos(STEP.0));
        }
        let report = serve_with(host, ctx, service);
        passes += 1;
        if done(host, &report) {
            break;
        }
    }
    passes
}

/// Fixed (structure): how long the thread of an earlier life runs after the stop of its module.
const THREAD_LINGERS: Duration = Duration::from_millis(50);

/// Fixed (structure): how long the thread of the lingering module waits for its module to drop.
const CLOSE_LIMIT: Duration = Duration::from_secs(60);

/// The threads of the lingering module that ended.
static LINGER_ENDED: AtomicUsize = AtomicUsize::new(0);

/// When the thread of the lingering module ended: a sleep of a loaded machine may last longer
/// than asked, and the bound counts from the end the thread really had.
static LINGER_END: Mutex<Option<Instant>> = Mutex::new(None);

/// A module whose preparation starts a thread that runs `THREAD_LINGERS` after its module
/// dropped, at its stop.
struct Lingering;

impl ModuleDefinition for Lingering {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let closed = Arc::new(AtomicBool::new(false));
        let watched = Arc::clone(&closed);
        open_thread(
            context.opener(),
            "test-idle-linger",
            Box::new(move |_thread| {
                // Its module dropped, looked at closely: the 50 ms count from the stop.
                let began = Instant::now();
                while !watched.load(Ordering::Acquire) && began.elapsed() < CLOSE_LIMIT {
                    std::thread::sleep(Duration::from_micros(100));
                }
                std::thread::sleep(THREAD_LINGERS);
                *LINGER_END.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
                LINGER_ENDED.fetch_add(1, Ordering::AcqRel);
            }),
        )?;
        Ok(Box::new(Lingers { closed }))
    }
}

/// The lingering module running: its thread's channel closed as it drops.
struct Lingers {
    closed: Arc<AtomicBool>,
}

impl Drop for Lingers {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
    }
}

impl PreparedModule for Lingers {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Lingers {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static LINGERING: Lingering = Lingering;
static P_LINGERING: PresentModule = present("idle_linger", &[], &LINGERING);

/// A module stopped whose thread runs 50 ms more, switched on again at once: it starts after the
/// end of its thread, in at most `50 ms / look + 2` passes, the host looked at again at its due,
/// never kept at work by the word of demand.
#[test]
fn a_switch_on_waiting_for_an_earlier_thread_costs_no_spin() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_LINGERING], true, &scheduler)?;
    host.set_main_step(STEP);
    let mut service = grace_service(long_grace_ms()?, &[])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let name = "idle_linger";
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        name,
        ModuleState::On
    ));
    switch_and_serve_with(&mut host, &mut ctx, &mut service, name, false)?;
    ask(&host, name, true, 3)?;
    // The pass that finds the wait.
    serve_with(&mut host, &mut ctx, &mut service);
    let waited = Instant::now();
    assert_eq!(host.board().state_of(name), Some(ModuleState::Starting));
    let passes = conduct(
        &mut host,
        &mut ctx,
        &mut service,
        Duration::from_secs(5),
        &mut |host, _| host.board().state_of(name) == Some(ModuleState::On),
    );
    assert_eq!(host.board().state_of(name), Some(ModuleState::On));
    assert_eq!(
        LINGER_ENDED.load(Ordering::Acquire),
        1,
        "started after its thread"
    );
    // The thread ran at least `THREAD_LINGERS` after the stop, longer on a loaded machine: the
    // looks until its end, plus two, and the preparation posted then its outcome.
    let ended = LINGER_END
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .ok_or("the thread ended")?;
    let ran = ended.saturating_duration_since(waited).max(THREAD_LINGERS);
    let looks = ran.as_nanos() / u128::from(STEP.0);
    let most = usize::try_from(looks).unwrap_or(usize::MAX) + 2 + 2;
    assert!(passes <= most, "{passes} passes, at most {most}");
    host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    drop(service);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static HELD_SEEN: Seen = Seen::new();
static HELD_OFFERER: Offerer = Offerer { seen: &HELD_SEEN };
static HELD_TAKER: Taker = Taker {
    from: "idle_ring",
    seen: &HELD_SEEN,
    keeps: Keeps::OutsideThread,
};
static P_HELD_OFFERER: PresentModule = present("idle_ring", &[], &HELD_OFFERER);
static P_HELD_TAKER: PresentModule = present("idle_window", &["idle_ring"], &HELD_TAKER);

/// An offer held past its time by a thread the host does not watch, a switch-on of its taker
/// waiting for it: refused by `module.offer_held` at most one look after that time, without a
/// pass between two looks.
#[test]
fn a_held_offer_past_its_wait_is_refused_on_time() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_HELD_OFFERER, &P_HELD_TAKER], true, &scheduler)?;
    host.set_main_step(STEP);
    let grace_ms = short_grace_ms()?;
    let mut service = grace_service(grace_ms, &[])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let window = "idle_window";
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        window,
        ModuleState::On
    ));
    switch_and_serve_with(&mut host, &mut ctx, &mut service, window, false)?;
    ask(&host, window, true, 93)?;
    // The pass that starts the wait for the lease: the wait begins at the latest with it.
    let waited = Instant::now();
    serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(host.board().state_of(window), Some(ModuleState::Starting));
    let passes = conduct(
        &mut host,
        &mut ctx,
        &mut service,
        Duration::from_secs(5),
        &mut |_, report| report.failed > 0,
    );
    let took = waited.elapsed();
    assert_eq!(host.board().state_of(window), Some(ModuleState::Off));
    let wait = Duration::from_millis(grace_ms);
    let look = Duration::from_nanos(STEP.0);
    let looks = wait.as_nanos() / look.as_nanos();
    let most = usize::try_from(looks).unwrap_or(usize::MAX) + 2;
    assert!(passes <= most, "{passes} passes, at most {most}");
    assert!(
        took >= wait,
        "refused {took:?} after the wait began, before its time {wait:?}"
    );
    HELD_SEEN.release();
    scheduler.stop();
    drop(commands);
    drop(service);
    assert!(closed(host), "the host kept its board");
    Ok(())
}
