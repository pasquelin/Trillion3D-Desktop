//! A value passed from a module required to the module that requires it (docs/design/core.md
//! §3.7): offered by a preparation, taken by the next, lent by a lease that gives it back as it
//! drops — in a stop, at the end of a thread, in the unwinding of a panic —, and gone with the
//! module that offered it.

use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, PoisonError};

use super::common::{
    DIRECTORY, Inert, Outcome, TRACK, ask, commands, install_launch, prepared_host, present,
    scheduler, serve, switch_and_serve, until, values, world,
};
use super::opener::open_thread;
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, MonotonicClock};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, OfferLease, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput, StopContext, Switch,
    codes,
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
    fn release(&self) {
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
        let mut declared = ModuleDeclarations::new();
        declared.offers(RING);
        Ok(declared)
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

/// A module that takes `RING` from `from`, leaves its mark, and keeps the lease — in its
/// running state, or on a thread of its own under `on_thread`.
pub(super) struct Taker {
    pub(super) from: &'static str,
    pub(super) seen: &'static Seen,
    pub(super) on_thread: bool,
}

impl ModuleDefinition for Taker {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.takes(self.from, RING);
        Ok(declared)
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
        let next = u32::try_from(marks.marks.len()).unwrap_or(u32::MAX);
        marks.marks.push(next);
        assert!(
            !self.seen.panics.swap(false, Ordering::Relaxed),
            "the taker panics on purpose"
        );
        if self.on_thread {
            let (release, released) = channel();
            *self
                .seen
                .release
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(release);
            // The lease stays on the thread until `released` closes.
            let thread = open_thread(
                context.opener(),
                "test-holder",
                Box::new(move |_context| {
                    let _ = released.recv();
                    drop(lease);
                }),
            )?;
            return Ok(Box::new(Holder { _thread: thread }));
        }
        Ok(Box::new(Leasing { _lease: lease }))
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
    on_thread: false,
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
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    assert_eq!(REACH_SEEN.found(), [Vec::<u32>::new()]);
    scheduler.stop();
    Ok(())
}

static BACK_SEEN: Seen = Seen::new();
static BACK_OFFERER: Offerer = Offerer { seen: &BACK_SEEN };
static BACK_TAKER: Taker = Taker {
    from: "back_ring",
    seen: &BACK_SEEN,
    on_thread: false,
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
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    switch_and_serve(&mut host, &mut ctx, "back_window", false)?;
    switch_and_serve(&mut host, &mut ctx, "back_window", true)?;
    assert_eq!(BACK_SEEN.found(), [vec![], vec![0]]);
    assert_eq!(BACK_SEEN.dropped.load(Ordering::Relaxed), 0);
    scheduler.stop();
    Ok(())
}

static THREAD_SEEN: Seen = Seen::new();
static THREAD_OFFERER: Offerer = Offerer { seen: &THREAD_SEEN };
static THREAD_TAKER: Taker = Taker {
    from: "thread_ring",
    seen: &THREAD_SEEN,
    on_thread: true,
};
static P_THREAD_OFFERER: PresentModule = present("thread_ring", &[], &THREAD_OFFERER);
static P_THREAD_TAKER: PresentModule = present("thread_window", &["thread_ring"], &THREAD_TAKER);

/// A lease kept on a thread of the taker comes back when that thread ends, after the stop of
/// the taker: switched on again, the taker finds the value, with its mark.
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
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    switch_and_serve(&mut host, &mut ctx, "thread_window", false)?;
    THREAD_SEEN.release();
    switch_and_serve(&mut host, &mut ctx, "thread_window", true)?;
    assert_eq!(THREAD_SEEN.found(), [vec![], vec![0]]);
    THREAD_SEEN.release();
    scheduler.stop();
    Ok(())
}

static WAIT_SEEN: Seen = Seen::new();
static WAIT_OFFERER: Offerer = Offerer { seen: &WAIT_SEEN };
static WAIT_TAKER: Taker = Taker {
    from: "wait_ring",
    seen: &WAIT_SEEN,
    on_thread: true,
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
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    switch_and_serve(&mut host, &mut ctx, "wait_window", false)?;
    ask(&host, "wait_window", true, 6)?;
    serve(&mut host, &mut ctx);
    serve(&mut host, &mut ctx);
    assert_eq!(
        WAIT_SEEN.found().len(),
        1,
        "prepared while its lease is out"
    );
    assert!(
        host.board().pending(),
        "a wait for a lease of an earlier life is not served again before its time"
    );
    WAIT_SEEN.release();
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        host.board().state_of("wait_window") != Some(ModuleState::Starting)
    }));
    assert_eq!(host.board().state_of("wait_window"), Some(ModuleState::On));
    assert_eq!(WAIT_SEEN.found().len(), 2);
    WAIT_SEEN.release();
    scheduler.stop();
    Ok(())
}

static PANIC_SEEN: Seen = Seen::new();
static PANIC_OFFERER: Offerer = Offerer { seen: &PANIC_SEEN };
static PANIC_TAKER: Taker = Taker {
    from: "panic_ring",
    seen: &PANIC_SEEN,
    on_thread: false,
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
        track: TRACK,
        world: &mut world,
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
    Ok(())
}

static DIES_SEEN: Seen = Seen::new();
static DIES_OFFERER: Offerer = Offerer { seen: &DIES_SEEN };
static DIES_TAKER: Taker = Taker {
    from: "dies_ring",
    seen: &DIES_SEEN,
    on_thread: false,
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
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    assert_eq!(DIES_SEEN.dropped.load(Ordering::Relaxed), 0);
    let off = Switch {
        on: false,
        cascade: true,
        dry_run: false,
        invocation: 3,
    };
    host.board().request("dies_ring", off)?;
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        host.board().state_of("dies_ring") == Some(ModuleState::Off)
    }));
    assert_eq!(host.board().state_of("dies_window"), Some(ModuleState::Off));
    // The job of a preparation that took the offer may still hold its place a moment, until
    // its worker drops it: the value drops then.
    assert!(until(|| DIES_SEEN.dropped.load(Ordering::Relaxed) == 1));
    scheduler.stop();
    Ok(())
}

static UNREQUIRED: Taker = Taker {
    from: "lonely_ring",
    seen: &DIES_SEEN,
    on_thread: false,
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
    on_thread: false,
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
        let mut declared = ModuleDeclarations::new();
        declared.offers(RING);
        Ok(declared)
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
    on_thread: false,
};
static P_STUCK_OFFERER: PresentModule = present("stuck_ring", &[], &STUCK_OFFERER);
static P_STUCK_TAKER: PresentModule = present("stuck_window", &["stuck_ring"], &STUCK_TAKER);

/// The service points a test looks at, at rest.
const SERVICE_POINTS_AT_REST: usize = 100;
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
        track: TRACK,
        world: &mut world,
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
    let mut lots_with_work = 0;
    for _ in 0..SERVICE_POINTS_AT_REST {
        if host.board().pending() {
            lots_with_work += 1;
        }
        serve(&mut host, &mut ctx);
    }
    assert_eq!(lots_with_work, 0);
    assert_eq!(
        host.board().state_of("stuck_window"),
        Some(ModuleState::Starting)
    );
    assert!(STUCK_SEEN.found().is_empty(), "never prepared");
    scheduler.stop();
    Ok(())
}
