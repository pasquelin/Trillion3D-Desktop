//! A value passed from a module required to the module that requires it (docs/design/core.md
//! §3.7): offered by a preparation, taken by the next, lent by a lease that gives it back as it
//! drops — in a stop, at the end of a thread, in the unwinding of a panic —, and gone with the
//! module that offered it.

use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;
use t3dd_base::test_support::{Outcome, TEST_RUN_LIMIT};

use super::common::{
    DIRECTORY, Heard, Inert, ask, behind, closed, commands, grace_service, head_of, install_launch,
    long_grace_ms, open_thread, past, place, points_with_work, prepared_host, present, said_host,
    scheduler, serve, serve_until, serve_until_with, serve_with, short_grace_ms, switch_and_serve,
    switch_and_serve_with, switch_of, until, values, world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, MonotonicClock, TrackId};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, OfferLease, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput, StopContext, codes,
};
use t3dd_tasks::DedicatedThread;

/// The name of the offer of the tests.
const RING: &str = "ring";

/// The value offered: the marks its takers left, and a count of its drops.
struct Marks {
    marks: Vec<u32>,
    dropped: &'static AtomicUsize,
}

impl Drop for Marks {
    fn drop(&mut self) {
        self.dropped.fetch_add(1, Ordering::Relaxed);
    }
}

/// What one pair of an offerer and a taker of the tests sees.
pub(super) struct Seen {
    /// The drops of the value offered.
    dropped: AtomicUsize,
    /// The marks the takers found, preparation after preparation.
    found: Mutex<Vec<Vec<u32>>>,
    /// Whether the next preparation of the taker panics once it took the offer.
    panics: AtomicBool,
    /// What ends the thread holding the lease, when the taker gives it to one.
    release: Mutex<Option<Sender<()>>>,
}

impl Seen {
    pub(super) const fn new() -> Self {
        Self {
            dropped: AtomicUsize::new(0),
            found: Mutex::new(Vec::new()),
            panics: AtomicBool::new(false),
            release: Mutex::new(None),
        }
    }

    pub(super) fn found(&self) -> Vec<Vec<u32>> {
        self.found
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Ends the thread holding the lease.
    pub(super) fn release(&self) {
        drop(
            self.release
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        );
    }
}

/// A module that offers `RING`.
pub(super) struct Offerer {
    pub(super) seen: &'static Seen,
}

impl ModuleDefinition for Offerer {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.offers(RING);
        })
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.offer(
            RING,
            Box::new(Marks {
                marks: Vec::new(),
                dropped: &self.seen.dropped,
            }),
        )?;
        Ok(Box::new(Inert))
    }
}

/// A taker prepared, then running, that holds its lease.
struct Leasing {
    _lease: OfferLease,
}

impl PreparedModule for Leasing {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Leasing {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// Where a taker keeps its lease.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Keeps {
    /// In its running state.
    Running,
    /// On a thread of the module, which the host watches.
    ModuleThread,
    /// On a thread outside the module, which the host does not watch.
    OutsideThread,
}

/// A module that takes `RING` from `from`, leaves its mark, and keeps the lease where `keeps`
/// says.
pub(super) struct Taker {
    pub(super) from: &'static str,
    pub(super) seen: &'static Seen,
    pub(super) keeps: Keeps,
}

impl ModuleDefinition for Taker {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.takes(self.from, RING);
        })
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let mut lease = context.take_offer(self.from, RING)?;
        let Some(marks) = lease.value_mut().downcast_mut::<Marks>() else {
            panic!("the offer is not the marks");
        };
        self.seen
            .found
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(marks.marks.clone());
        let next = t3dd_base::noise::saturated_u32(marks.marks.len());
        marks.marks.push(next);
        assert!(
            !self.seen.panics.swap(false, Ordering::Relaxed),
            "the taker panics on purpose"
        );
        if self.keeps == Keeps::Running {
            return Ok(Box::new(Leasing { _lease: lease }));
        }
        let (release, released) = channel::<()>();
        *self
            .seen
            .release
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(release);
        // The lease stays on the thread until `released` closes.
        let hold = move || {
            let _ = released.recv_timeout(TEST_RUN_LIMIT);
            drop(lease);
        };
        if self.keeps == Keeps::OutsideThread {
            std::thread::spawn(hold);
            return Ok(Box::new(Inert));
        }
        let thread = open_thread(
            context.opener(),
            "test-holder",
            Box::new(move |_context| hold()),
        )?;
        Ok(Box::new(Holder { _thread: thread }))
    }
}

/// A taker that gave its lease to a thread.
struct Holder {
    _thread: DedicatedThread,
}

impl PreparedModule for Holder {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Holder {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static REACH_SEEN: Seen = Seen::new();
static REACH_OFFERER: Offerer = Offerer { seen: &REACH_SEEN };
static REACH_TAKER: Taker = Taker {
    from: "reach_ring",
    seen: &REACH_SEEN,
    keeps: Keeps::Running,
};
static P_REACH_OFFERER: PresentModule = present("reach_ring", &[], &REACH_OFFERER);
static P_REACH_TAKER: PresentModule = present("reach_window", &["reach_ring"], &REACH_TAKER);

/// The value a module offers reaches the module that requires it, prepared at the launch on
/// the next rank.
#[test]
fn an_offer_reaches_the_module_that_requires_it() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(
        &[&P_REACH_OFFERER, &P_REACH_TAKER],
        true,
        &scheduler,
        &commands,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    assert_eq!(REACH_SEEN.found(), [Vec::<u32>::new()]);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static BACK_SEEN: Seen = Seen::new();
static BACK_OFFERER: Offerer = Offerer { seen: &BACK_SEEN };
static BACK_TAKER: Taker = Taker {
    from: "back_ring",
    seen: &BACK_SEEN,
    keeps: Keeps::Running,
};
static P_BACK_OFFERER: PresentModule = present("back_ring", &[], &BACK_OFFERER);
static P_BACK_TAKER: PresentModule = present("back_window", &["back_ring"], &BACK_TAKER);

/// The taker stopped, its lease drops with it and the value comes back: the taker switched on
/// again finds it, with the mark its first life left.
#[test]
fn an_offer_comes_back_when_its_taker_stops() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(
        &[&P_BACK_OFFERER, &P_BACK_TAKER],
        true,
        &scheduler,
        &commands,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    switch_and_serve(&mut host, &mut ctx, "back_window", false)?;
    switch_and_serve(&mut host, &mut ctx, "back_window", true)?;
    assert_eq!(BACK_SEEN.found(), [vec![], vec![0]]);
    assert_eq!(BACK_SEEN.dropped.load(Ordering::Relaxed), 0);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static THREAD_SEEN: Seen = Seen::new();
static THREAD_OFFERER: Offerer = Offerer { seen: &THREAD_SEEN };
static THREAD_TAKER: Taker = Taker {
    from: "thread_ring",
    seen: &THREAD_SEEN,
    keeps: Keeps::ModuleThread,
};
static P_THREAD_OFFERER: PresentModule = present("thread_ring", &[], &THREAD_OFFERER);
static P_THREAD_TAKER: PresentModule = present("thread_window", &["thread_ring"], &THREAD_TAKER);

/// A lease kept on a thread of the taker comes back when that thread ends, after the stop of
/// the taker, within the time its stop gives it: switched on again, the taker finds the value,
/// with its mark.
#[test]
fn an_offer_comes_back_when_a_thread_holding_it_ends() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(
        &[&P_THREAD_OFFERER, &P_THREAD_TAKER],
        true,
        &scheduler,
        &commands,
    )?;
    let mut service = grace_service(long_grace_ms()?, &[])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let window = "thread_window";
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        window,
        ModuleState::On
    ));
    switch_and_serve_with(&mut host, &mut ctx, &mut service, window, false)?;
    THREAD_SEEN.release();
    switch_and_serve_with(&mut host, &mut ctx, &mut service, window, true)?;
    assert_eq!(THREAD_SEEN.found(), [vec![], vec![0]]);
    THREAD_SEEN.release();
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static WAIT_SEEN: Seen = Seen::new();
static WAIT_OFFERER: Offerer = Offerer { seen: &WAIT_SEEN };
static WAIT_TAKER: Taker = Taker {
    from: "wait_ring",
    seen: &WAIT_SEEN,
    keeps: Keeps::ModuleThread,
};
static P_WAIT_OFFERER: PresentModule = present("wait_ring", &[], &WAIT_OFFERER);
static P_WAIT_TAKER: PresentModule = present("wait_window", &["wait_ring"], &WAIT_TAKER);

/// A taker switched on again while a thread of its earlier life still holds the value waits,
/// unprepared, the work of the board kept up for the time its stop gives that thread; the
/// thread ends, the lease comes back, and the taker is prepared.
#[test]
fn a_taker_restarted_waits_for_its_offer() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(
        &[&P_WAIT_OFFERER, &P_WAIT_TAKER],
        true,
        &scheduler,
        &commands,
    )?;
    let mut service = grace_service(long_grace_ms()?, &[])?;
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
        "wait_window",
        ModuleState::On
    ));
    switch_and_serve_with(&mut host, &mut ctx, &mut service, "wait_window", false)?;
    ask(&host, "wait_window", true, 6)?;
    serve_with(&mut host, &mut ctx, &mut service);
    serve_with(&mut host, &mut ctx, &mut service);
    // A preparation posted by these passes would have run before this job.
    assert!(behind(&scheduler)?);
    assert_eq!(
        WAIT_SEEN.found().len(),
        1,
        "prepared while its lease is out"
    );
    assert!(
        host.service_due().is_some() && !host.board().pending(),
        "a wait for a lease of an earlier life is looked at again at a due, never at each pass"
    );
    WAIT_SEEN.release();
    assert!(until(|| {
        serve_with(&mut host, &mut ctx, &mut service);
        host.board().state_of("wait_window") != Some(ModuleState::Starting)
    }));
    assert_eq!(host.board().state_of("wait_window"), Some(ModuleState::On));
    assert_eq!(WAIT_SEEN.found().len(), 2);
    WAIT_SEEN.release();
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static PANIC_SEEN: Seen = Seen::new();
static PANIC_OFFERER: Offerer = Offerer { seen: &PANIC_SEEN };
static PANIC_TAKER: Taker = Taker {
    from: "panic_ring",
    seen: &PANIC_SEEN,
    keeps: Keeps::Running,
};
static P_PANIC_OFFERER: PresentModule = present("panic_ring", &[], &PANIC_OFFERER);
static P_PANIC_TAKER: PresentModule = present("panic_window", &["panic_ring"], &PANIC_TAKER);

/// A taker whose preparation panics with the lease in hand gives the value back as it
/// unwinds: switched on again, it finds the value, with the mark the panicking life left.
#[test]
fn a_panicking_taker_gives_its_offer_back() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(
        &[&P_PANIC_OFFERER, &P_PANIC_TAKER],
        false,
        &scheduler,
        &commands,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    switch_and_serve(&mut host, &mut ctx, "panic_ring", true)?;
    PANIC_SEEN.panics.store(true, Ordering::Relaxed);
    ask(&host, "panic_window", true, 8)?;
    assert!(until(|| serve(&mut host, &mut ctx).failed > 0));
    assert_eq!(
        host.board().state_of("panic_window"),
        Some(ModuleState::Off)
    );
    switch_and_serve(&mut host, &mut ctx, "panic_window", true)?;
    assert_eq!(PANIC_SEEN.found().last(), Some(&vec![0]));
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static DIES_SEEN: Seen = Seen::new();
static DIES_OFFERER: Offerer = Offerer { seen: &DIES_SEEN };
static DIES_TAKER: Taker = Taker {
    from: "dies_ring",
    seen: &DIES_SEEN,
    keeps: Keeps::Running,
};
static P_DIES_OFFERER: PresentModule = present("dies_ring", &[], &DIES_OFFERER);
static P_DIES_TAKER: PresentModule = present("dies_window", &["dies_ring"], &DIES_TAKER);

/// The module that offers, switched off with the cascade, stops its taker first: the lease
/// gives the value back, the host lets its place go, and the value drops, once.
#[test]
fn an_offer_dies_with_its_offerer() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(
        &[&P_DIES_OFFERER, &P_DIES_TAKER],
        true,
        &scheduler,
        &commands,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    assert_eq!(DIES_SEEN.dropped.load(Ordering::Relaxed), 0);
    drop(
        host.board()
            .request("dies_ring", switch_of(false, true, 3))?,
    );
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "dies_ring",
        ModuleState::Off
    ));
    assert_eq!(host.board().state_of("dies_window"), Some(ModuleState::Off));
    // The job of a preparation that took the offer may still hold its place a moment, until
    // its worker drops it: the value drops then.
    assert!(until(|| DIES_SEEN.dropped.load(Ordering::Relaxed) == 1));
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static UNREQUIRED: Taker = Taker {
    from: "lonely_ring",
    seen: &DIES_SEEN,
    keeps: Keeps::Running,
};
static P_LONELY_OFFERER: PresentModule = present("lonely_ring", &[], &DIES_OFFERER);
static P_UNREQUIRED: PresentModule = present("unrequired", &[], &UNREQUIRED);

/// An offer taken from a module the taker does not require refuses the declaration.
#[test]
fn an_offer_from_an_unrequired_module_is_refused() {
    let declared = ModuleHost::declare(
        &[&P_LONELY_OFFERER, &P_UNREQUIRED],
        DIRECTORY,
        values(),
        MonotonicClock::start(),
    );
    assert_eq!(
        declared.err().map(|error| error.code),
        Some(codes::OFFER_NOT_REQUIRED)
    );
}

static FIRST_TAKER: Taker = Taker {
    from: "shared_ring",
    seen: &DIES_SEEN,
    keeps: Keeps::Running,
};
static P_SHARED_OFFERER: PresentModule = present("shared_ring", &[], &DIES_OFFERER);
static P_FIRST_TAKER: PresentModule = present("first_window", &["shared_ring"], &FIRST_TAKER);
static P_SECOND_TAKER: PresentModule = present("second_window", &["shared_ring"], &FIRST_TAKER);

/// One offer taken by two modules refuses the declaration.
#[test]
fn an_offer_taken_twice_is_refused() {
    let declared = ModuleHost::declare(
        &[&P_SHARED_OFFERER, &P_FIRST_TAKER, &P_SECOND_TAKER],
        DIRECTORY,
        values(),
        MonotonicClock::start(),
    );
    assert_eq!(
        declared.err().map(|error| error.code),
        Some(codes::OFFER_TAKEN_TWICE)
    );
}

/// A module that offers `RING`, and whose preparation says itself blocked, for the session.
struct BlockedOfferer;

impl ModuleDefinition for BlockedOfferer {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.offers(RING);
        })
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Err(context.blocked(
            "test.device",
            t3dd_base::message!("the device of the tests never comes"),
            None,
        ))
    }
}

static STUCK_SEEN: Seen = Seen::new();
static STUCK_OFFERER: BlockedOfferer = BlockedOfferer;
static STUCK_TAKER: Taker = Taker {
    from: "stuck_ring",
    seen: &STUCK_SEEN,
    keeps: Keeps::Running,
};
static P_STUCK_OFFERER: PresentModule = present("stuck_ring", &[], &STUCK_OFFERER);
static P_STUCK_TAKER: PresentModule = present("stuck_window", &["stuck_ring"], &STUCK_TAKER);

/// The service points a test gives the host to settle, before it looks at the rest.
const SERVICE_POINTS_TO_SETTLE: usize = 8;

/// A taker waiting for the outcome of a module that makes its offer, blocked for the whole
/// session, keeps nothing at work: the outcome, the unblocking or the failure of that module
/// wakes node S3, so no lot of service runs while nothing changes.
#[test]
fn a_taker_waiting_for_a_blocked_supplier_lets_the_node_rest() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(
        &[&P_STUCK_OFFERER, &P_STUCK_TAKER],
        false,
        &scheduler,
        &commands,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "stuck_window", true, 7)?;
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        matches!(
            host.board().state_of("stuck_ring"),
            Some(ModuleState::Blocked { .. })
        )
    }));
    for _ in 0..SERVICE_POINTS_TO_SETTLE {
        if !host.board().pending() {
            break;
        }
        serve(&mut host, &mut ctx);
    }
    assert_eq!(points_with_work(&mut host, &mut ctx, serve), 0);
    assert_eq!(
        host.board().state_of("stuck_window"),
        Some(ModuleState::Starting)
    );
    assert!(STUCK_SEEN.found().is_empty(), "never prepared");
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static OUTSIDE_SEEN: Seen = Seen::new();
static OUTSIDE_OFFERER: Offerer = Offerer {
    seen: &OUTSIDE_SEEN,
};
static OUTSIDE_TAKER: Taker = Taker {
    from: "outside_ring",
    seen: &OUTSIDE_SEEN,
    keeps: Keeps::OutsideThread,
};
static P_OUTSIDE_OFFERER: PresentModule = present("outside_ring", &[], &OUTSIDE_OFFERER);
static P_OUTSIDE_TAKER: PresentModule =
    present("outside_window", &["outside_ring"], &OUTSIDE_TAKER);

/// The service points a test of a lease held serves while it waits.
const SERVICE_POINTS_HELD: usize = 3;

/// A taker switched on again while a thread the host does not watch still holds the lease of
/// its earlier life waits for the lease itself, unprepared and the work of the board kept up,
/// within the time its stop gives; the lease comes back, and the taker is prepared and runs.
#[test]
fn a_taker_waits_for_a_lease_held_outside_its_threads() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(
        &[&P_OUTSIDE_OFFERER, &P_OUTSIDE_TAKER],
        true,
        &scheduler,
        &commands,
    )?;
    let mut service = grace_service(long_grace_ms()?, &[])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let window = "outside_window";
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        window,
        ModuleState::On
    ));
    switch_and_serve_with(&mut host, &mut ctx, &mut service, window, false)?;
    ask(&host, window, true, 91)?;
    for _ in 0..SERVICE_POINTS_HELD {
        serve_with(&mut host, &mut ctx, &mut service);
        assert_eq!(host.board().state_of(window), Some(ModuleState::Starting));
        assert!(
            host.service_due().is_some() && !host.board().pending(),
            "the wait for a lease is looked at again at a due"
        );
    }
    // A preparation posted by these passes would have run before this job.
    assert!(behind(&scheduler)?);
    assert_eq!(
        OUTSIDE_SEEN.found().len(),
        1,
        "prepared while its lease is out"
    );
    OUTSIDE_SEEN.release();
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        window,
        ModuleState::On
    ));
    assert_eq!(OUTSIDE_SEEN.found(), [vec![], vec![0]]);
    OUTSIDE_SEEN.release();
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static PAST_SEEN: Seen = Seen::new();
static PAST_OFFERER: Offerer = Offerer { seen: &PAST_SEEN };
static PAST_TAKER: Taker = Taker {
    from: "past_ring",
    seen: &PAST_SEEN,
    keeps: Keeps::OutsideThread,
};
static P_PAST_OFFERER: PresentModule = present("past_ring", &[], &PAST_OFFERER);
static P_PAST_TAKER: PresentModule = present("past_window", &["past_ring"], &PAST_TAKER);

/// The invocation that asks the taker whose lease stays out on again.
const PAST_INVOCATION: u64 = 92;

/// A lease still out past the time the stop of its taker gives fails the switch-on of the
/// taker: `module.start_failed` says the invocation and `module.offer_held`, and the taker
/// stays off, never prepared again.
#[test]
fn a_lease_held_past_its_time_fails_the_start() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_PAST_OFFERER, &P_PAST_TAKER], true, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.start_failed"])?;
    let grace_ms = short_grace_ms()?;
    let mut service = grace_service(grace_ms, &[])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let window = "past_window";
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        window,
        ModuleState::On
    ));
    switch_and_serve_with(&mut host, &mut ctx, &mut service, window, false)?;
    ask(&host, window, true, PAST_INVOCATION)?;
    // The first pass starts the wait for the lease; the next, past its time, ends it.
    serve_with(&mut host, &mut ctx, &mut service);
    let waited = Instant::now();
    assert_eq!(host.board().state_of(window), Some(ModuleState::Starting));
    assert!(past(waited, grace_ms));
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(report.failed, 1, "{report:?}");
    assert_eq!(host.board().state_of(window), Some(ModuleState::Off));
    let place = place(&host, window)?;
    let said: Vec<[u64; 4]> = heard
        .said(&commands)
        .iter()
        .map(|(_, words)| [words[0], words[1], words[2], words[3]])
        .collect();
    assert_eq!(
        said,
        [[
            place,
            head_of(window),
            PAST_INVOCATION,
            head_of(codes::OFFER_HELD.as_str())
        ]]
    );
    assert!(behind(&scheduler)?);
    assert_eq!(PAST_SEEN.found().len(), 1, "never prepared again");
    PAST_SEEN.release();
    scheduler.stop();
    drop(commands);
    drop(service);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// Fixed (structure): a name of an offer no module of the tests declares.
const UNDECLARED: &str = "not_offered";

/// What the preparation of an asker read: whether its offer has a taker, and the answer for a
/// name it does not declare, by its code.
type AskerAnswers = (
    Result<bool, t3dd_base::ErrorCode>,
    Option<t3dd_base::ErrorCode>,
);

/// A module that offers `RING` and asks, in its preparation, whether its offer has a taker, and
/// whether `UNDECLARED` has one.
struct Asker {
    answers: &'static Mutex<Option<AskerAnswers>>,
}

impl ModuleDefinition for Asker {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.offers(RING);
        })
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let taken = context.offer_taken(RING).map_err(|error| error.code);
        let undeclared = context
            .offer_taken(UNDECLARED)
            .err()
            .map(|error| error.code);
        *self.answers.lock().unwrap_or_else(PoisonError::into_inner) = Some((taken, undeclared));
        Ok(Box::new(Inert))
    }
}

static ASKED_ANSWERS: Mutex<Option<AskerAnswers>> = Mutex::new(None);
static ASKED: Asker = Asker {
    answers: &ASKED_ANSWERS,
};
static P_ASKED: PresentModule = present("asked_ring", &[], &ASKED);
static ASKED_SEEN: Seen = Seen::new();
static ASKED_TAKER: Taker = Taker {
    from: "asked_ring",
    seen: &ASKED_SEEN,
    keeps: Keeps::Running,
};
static P_ASKED_TAKER: PresentModule = present("asked_window", &["asked_ring"], &ASKED_TAKER);
static ALONE_ANSWERS: Mutex<Option<AskerAnswers>> = Mutex::new(None);
static ALONE: Asker = Asker {
    answers: &ALONE_ANSWERS,
};
static P_ALONE: PresentModule = present("alone_ring", &[], &ALONE);

/// A preparation knows whether the offer it would make has a taker: yes when a module present
/// takes it, switched off as it is; no when no module takes it; a name it does not declare is
/// refused `module.offer_undeclared`.
#[test]
fn an_offer_knows_whether_it_is_taken() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    for (present, name, answers, expected) in [
        (
            [&P_ASKED, &P_ASKED_TAKER].as_slice(),
            "asked_ring",
            &ASKED_ANSWERS,
            true,
        ),
        ([&P_ALONE].as_slice(), "alone_ring", &ALONE_ANSWERS, false),
    ] {
        let mut host = prepared_host(present, false, &scheduler, &commands)?;
        switch_and_serve(&mut host, &mut ctx, name, true)?;
        let read = answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .ok_or("the asker was prepared")?;
        assert_eq!(
            read,
            (Ok(expected), Some(codes::OFFER_UNDECLARED)),
            "{name}"
        );
        if let Some(taker) = present.get(1) {
            assert_eq!(
                host.board().state_of(taker.name.0),
                Some(ModuleState::Off),
                "the taker stays off"
            );
        }
        assert!(closed(host), "the host kept its board");
    }
    scheduler.stop();
    Ok(())
}

/// What the preparation of a module that offers nothing read: the answer of `offer_taken`, then
/// that of `offer`, by their codes.
type SilentAnswers = (
    Result<bool, t3dd_base::ErrorCode>,
    Result<(), t3dd_base::ErrorCode>,
);

/// A module that declares no offer and asks, in its preparation, whether `RING` has a taker, then
/// offers it.
struct Silent {
    answers: &'static Mutex<Option<SilentAnswers>>,
}

impl ModuleDefinition for Silent {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let taken = context.offer_taken(RING).map_err(|error| error.code);
        let offered = context
            .offer(RING, Box::new(()))
            .map_err(|error| error.code);
        *self.answers.lock().unwrap_or_else(PoisonError::into_inner) = Some((taken, offered));
        Ok(Box::new(Inert))
    }
}

static SILENT_ANSWERS: Mutex<Option<SilentAnswers>> = Mutex::new(None);
static SILENT: Silent = Silent {
    answers: &SILENT_ANSWERS,
};
static P_SILENT: PresentModule = present("silent_ring", &[], &SILENT);

/// A module that declares no offer has no list of offers, read as an empty one: whether a name
/// has a taker and the offer of that name are both refused `module.offer_undeclared` — never
/// « no taker », never an offer accepted.
#[test]
fn an_offer_of_a_module_that_offers_nothing_is_refused() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let mut host = prepared_host(&[&P_SILENT], false, &scheduler, &commands)?;
    switch_and_serve(&mut host, &mut ctx, "silent_ring", true)?;
    let read = SILENT_ANSWERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .ok_or("the module was prepared")?;
    assert_eq!(
        read,
        (Err(codes::OFFER_UNDECLARED), Err(codes::OFFER_UNDECLARED))
    );
    assert!(closed(host), "the host kept its board");
    scheduler.stop();
    Ok(())
}

/// The name of the value the program of the host offers in the tests.
const HOST_VALUE: &str = "test.host_value";

/// The value the program of the host offers in the tests.
const HOST_NUMBER: u32 = 251;

/// What a module that takes the value of the host saw at each of its preparations: the number
/// it read, or the code of the refusal.
struct HostTaker {
    seen: &'static Mutex<Vec<Result<u32, t3dd_base::ErrorCode>>>,
}

impl ModuleDefinition for HostTaker {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| declared.takes_from_host(HOST_VALUE))
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let read = match context.take_host_offer(HOST_VALUE) {
            Ok(mut lease) => lease
                .value_mut()
                .downcast_mut::<u32>()
                .copied()
                .ok_or(codes::OFFER_UNDECLARED),
            Err(error) => Err(error.code),
        };
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(read);
        // The module goes on without the value: an absent value is no failure.
        Ok(Box::new(Inert))
    }
}

static REACHED_SEEN: Mutex<Vec<Result<u32, t3dd_base::ErrorCode>>> = Mutex::new(Vec::new());
static REACHED: HostTaker = HostTaker {
    seen: &REACHED_SEEN,
};
static P_REACHED: PresentModule = present("host_taker", &[], &REACHED);

/// A value the program of the host offers at its launch reaches the module that takes it, at
/// each of its lives: the lease gives it back to its place, and the next switch-on takes it
/// again.
#[test]
fn a_host_offer_reaches_its_module() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host =
        ModuleHost::declare(&[&P_REACHED], DIRECTORY, values(), MonotonicClock::start())?;
    host.host_offer(HOST_VALUE, Box::new(HOST_NUMBER));
    super::common::prepare_and_attach(&mut host, true, &scheduler, &commands, commands.clock())?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    switch_and_serve(&mut host, &mut ctx, "host_taker", false)?;
    switch_and_serve(&mut host, &mut ctx, "host_taker", true)?;
    assert_eq!(
        *REACHED_SEEN.lock().unwrap_or_else(PoisonError::into_inner),
        [Ok(HOST_NUMBER), Ok(HOST_NUMBER)]
    );
    host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static MISSING_SEEN: Mutex<Vec<Result<u32, t3dd_base::ErrorCode>>> = Mutex::new(Vec::new());
static MISSING: HostTaker = HostTaker {
    seen: &MISSING_SEEN,
};
static P_MISSING: PresentModule = present("host_taker", &[], &MISSING);

/// A value the program of the host did not offer is absent, `module.offer_absent`, and the
/// module that takes it starts without it: no failure.
#[test]
fn a_missing_host_offer_is_absent_not_a_failure() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_MISSING], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    assert_eq!(
        *MISSING_SEEN.lock().unwrap_or_else(PoisonError::into_inner),
        [Err(codes::OFFER_ABSENT)]
    );
    assert_eq!(host.board().state_of("host_taker"), Some(ModuleState::On));
    host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static TWICE_SEEN: Mutex<Vec<Result<u32, t3dd_base::ErrorCode>>> = Mutex::new(Vec::new());
static TWICE: HostTaker = HostTaker { seen: &TWICE_SEEN };
static P_TAKER_ONE: PresentModule = present("host_taker_one", &[], &TWICE);
static P_TAKER_TWO: PresentModule = present("host_taker_two", &[], &TWICE);

/// Two modules that take one value of the host are refused at the launch, both named: the second
/// would find the value held at each of its switch-ons.
#[test]
fn a_host_offer_taken_twice_is_refused_at_the_launch() {
    let refused = ModuleHost::declare(
        &[&P_TAKER_ONE, &P_TAKER_TWO],
        DIRECTORY,
        values(),
        MonotonicClock::start(),
    );
    let Err(error) = refused else {
        panic!("two takers of one value of the host were declared");
    };
    assert_eq!(error.code, codes::OFFER_TAKEN_TWICE);
    let text = error.to_string();
    assert!(
        text.contains("host_taker_one") && text.contains("host_taker_two"),
        "{text}"
    );
}
