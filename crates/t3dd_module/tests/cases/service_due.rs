//! The due of service of a module (`docs/design/core.md` §3.7): a module running says when it
//! wants to be served again without a request (`RunningModule::service_due`); node S3 serves it
//! once that instant has passed, once; the due dies with its life; `module.status` says it.

use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use super::common::{
    KeptOpener, Outcome, SPENT_LOT, TRACK, closed, commands, install_launch, prepared_host,
    present, result, said_host, scheduler, serve, serve_in, switch_and_serve, until, world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, MonotonicClock, NanoDuration, Nanos};
use t3dd_module::commands::{DueEntry, HostStatus};
use t3dd_module::{
    ChangeCause, ModuleDeclarations, ModuleDefinition, ModuleOpener, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput, StopContext,
};

/// Fixed (structure): the delay of a due the test waits to pass, short against any wait.
const SHORT: NanoDuration = NanoDuration(1_000_000);

/// Fixed (structure): the delay of a due no test reaches: an hour.
const FAR: NanoDuration = NanoDuration(3_600_000_000_000);

/// What a module of the tests that holds dues counts and keeps: the calls of its `serve`, the
/// dues it has left to give, the opener and the clock of its last preparation, and the last due
/// it gave, plus one (0: none).
struct DueSeen {
    served: AtomicUsize,
    dues_left: AtomicUsize,
    opener: KeptOpener,
    clock: Mutex<Option<MonotonicClock>>,
    last_due: AtomicU64,
}

impl DueSeen {
    const fn new() -> Self {
        Self {
            served: AtomicUsize::new(0),
            dues_left: AtomicUsize::new(0),
            opener: KeptOpener::new(),
            clock: Mutex::new(None),
            last_due: AtomicU64::new(0),
        }
    }

    /// The calls of its `serve` so far.
    fn served(&self) -> usize {
        self.served.load(Ordering::Relaxed)
    }

    /// Its next `count` services each give a due; the services after, none.
    fn give(&self, count: usize) {
        self.dues_left.store(count, Ordering::Relaxed);
    }

    /// The last due its `serve` gave; `None` when it gave none.
    fn last_due(&self) -> Option<Nanos> {
        self.last_due
            .load(Ordering::Relaxed)
            .checked_sub(1)
            .map(Nanos)
    }

    /// Whether the clock of the engine has passed its last due.
    fn due_passed(&self) -> bool {
        let clock = *self.clock.lock().unwrap_or_else(PoisonError::into_inner);
        match (clock, self.last_due()) {
            (Some(clock), Some(due)) => clock.now() >= due,
            _ => false,
        }
    }

    /// The opener of its last preparation, to ask its service by.
    fn opener(&self) -> Outcome<ModuleOpener> {
        self.opener.take()
    }
}

/// A module whose `serve` gives, while it has some left, a due `delay` after the instant it is
/// served, and none after.
struct Timed {
    seen: &'static DueSeen,
    delay: NanoDuration,
}

impl ModuleDefinition for Timed {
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
        Ok(Box::new(TimedRunning {
            seen: self.seen,
            delay: self.delay,
            clock,
            due: None,
        }))
    }
}

/// The timed module prepared, then running.
struct TimedRunning {
    seen: &'static DueSeen,
    delay: NanoDuration,
    clock: MonotonicClock,
    due: Option<Nanos>,
}

impl PreparedModule for TimedRunning {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for TimedRunning {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        self.seen.served.fetch_add(1, Ordering::Relaxed);
        let left = self
            .seen
            .dues_left
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                left.checked_sub(1)
            })
            .is_ok();
        self.due = left.then(|| Nanos(self.clock.now().0.saturating_add(self.delay.0)));
        let word = self.due.map_or(0, |due| due.0.saturating_add(1));
        self.seen.last_due.store(word, Ordering::Relaxed);
    }

    fn service_due(&self) -> Option<Nanos> {
        self.due
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// The dues `module.status` says, as pairs of the module and the instant.
fn dues_said(commands: &t3dd_command::Registry) -> Outcome<Vec<DueEntry>> {
    let status: HostStatus = result(commands, "module.status", "{}")?;
    Ok(status.dues)
}

static AGAIN_SEEN: DueSeen = DueSeen::new();
static AGAIN: Timed = Timed {
    seen: &AGAIN_SEEN,
    delay: SHORT,
};
static P_AGAIN: PresentModule = present("served_again", &[], &AGAIN);
static CUT_FIRST_SEEN: DueSeen = DueSeen::new();
static CUT_FIRST: Timed = Timed {
    seen: &CUT_FIRST_SEEN,
    delay: SHORT,
};
static P_CUT_FIRST: PresentModule = present("cut_first", &[], &CUT_FIRST);
static CUT_SECOND_SEEN: DueSeen = DueSeen::new();
static CUT_SECOND: Timed = Timed {
    seen: &CUT_SECOND_SEEN,
    delay: SHORT,
};
static P_CUT_SECOND: PresentModule = present("cut_second", &[], &CUT_SECOND);

/// A module whose `serve` gives now plus a delay is served again, without a request, by the
/// first pass after the delay; between the two, the host says that due, and no word of demand
/// is raised. When the share of the lot cuts the pass before the service a due caused, the word
/// is raised, and the next lot serves it.
#[test]
fn a_module_is_served_again_at_its_due() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_AGAIN], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    AGAIN_SEEN.give(1);
    let opener = AGAIN_SEEN.opener()?;
    opener.request_service();
    assert_eq!(serve(&mut host, &mut ctx).served, 1);
    let due = AGAIN_SEEN.last_due().ok_or("the service gave a due")?;
    assert_eq!(host.service_due(), Some(due));
    assert!(!host.board().pending(), "a due raises no word of demand");
    assert!(
        until(|| AGAIN_SEEN.due_passed()),
        "the clock passes the due"
    );
    let again = serve(&mut host, &mut ctx);
    assert_eq!(again.served, 1, "served again at its due: {again:?}");
    assert_eq!(AGAIN_SEEN.served(), 2);
    drop(opener);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");

    // The share cuts the pass between the two services its dues cause: the word is raised, and
    // the next lot serves the module left.
    let scheduler = super::common::scheduler()?;
    let mut host = prepared_host(&[&P_CUT_FIRST, &P_CUT_SECOND], true, &scheduler, &commands)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let seen = [&CUT_FIRST_SEEN, &CUT_SECOND_SEEN];
    let openers = seen
        .iter()
        .map(|seen| {
            seen.give(1);
            seen.opener()
        })
        .collect::<Outcome<Vec<_>>>()?;
    openers.iter().for_each(ModuleOpener::request_service);
    assert_eq!(serve(&mut host, &mut ctx).served, 2);
    assert!(until(|| seen.iter().all(|seen| seen.due_passed())));
    let cut = serve_in(&mut host, &mut ctx, SPENT_LOT);
    assert_eq!(cut.served, 1, "{cut:?}");
    assert!(cut.unfinished, "{cut:?}");
    assert!(host.board().pending(), "the service left is asked again");
    let next = serve(&mut host, &mut ctx);
    assert_eq!(next.served, 1, "{next:?}");
    assert_eq!(seen.iter().map(|seen| seen.served()).sum::<usize>(), 4);
    drop(openers);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static ONCE_SEEN: DueSeen = DueSeen::new();
static ONCE: Timed = Timed {
    seen: &ONCE_SEEN,
    delay: SHORT,
};
static P_ONCE: PresentModule = present("served_once", &[], &ONCE);

/// The service a due causes gives none: the module is served no more, and the host holds no
/// due.
#[test]
fn a_due_is_served_once() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_ONCE], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    ONCE_SEEN.give(1);
    let opener = ONCE_SEEN.opener()?;
    opener.request_service();
    assert_eq!(serve(&mut host, &mut ctx).served, 1);
    assert!(host.service_due().is_some(), "the host holds its due");
    assert!(until(|| ONCE_SEEN.due_passed()), "the clock passes the due");
    assert_eq!(serve(&mut host, &mut ctx).served, 1);
    assert_eq!(host.service_due(), None, "the due was served");
    for _ in 0..10 {
        assert_eq!(serve(&mut host, &mut ctx).served, 0);
        assert!(!host.board().pending());
    }
    assert_eq!(ONCE_SEEN.served(), 2);
    drop(opener);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static ENDED_SEEN: DueSeen = DueSeen::new();
static ENDED: Timed = Timed {
    seen: &ENDED_SEEN,
    delay: FAR,
};
static P_ENDED: PresentModule = present("due_ended", &[], &ENDED);
static STOPPED_SEEN: DueSeen = DueSeen::new();
static STOPPED: Timed = Timed {
    seen: &STOPPED_SEEN,
    delay: FAR,
};
static P_STOPPED: PresentModule = present("due_stopped", &[], &STOPPED);
static DROPPED_SEEN: DueSeen = DueSeen::new();
static DROPPED: Timed = Timed {
    seen: &DROPPED_SEEN,
    delay: FAR,
};
static P_DROPPED: PresentModule = present("due_dropped", &[], &DROPPED);

/// A module switched off before its due is not served, the host holds no due, and the module
/// switched on again starts without one. The stop of the host leaves no due either, and the
/// board says none; nor does a host dropped without its stop, whose board outlives it.
#[test]
fn a_due_dies_with_its_life() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_ENDED], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    ENDED_SEEN.give(1);
    ENDED_SEEN.opener()?.request_service();
    assert_eq!(serve(&mut host, &mut ctx).served, 1);
    assert!(host.service_due().is_some(), "the host holds its due");
    switch_and_serve(&mut host, &mut ctx, "due_ended", false)?;
    assert_eq!(host.service_due(), None, "the due fell with its life");
    switch_and_serve(&mut host, &mut ctx, "due_ended", true)?;
    assert_eq!(host.service_due(), None, "a new life starts without a due");
    assert_eq!(ENDED_SEEN.served(), 1);
    drop(ENDED_SEEN.opener()?);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");

    // The stop of the host.
    let scheduler = super::common::scheduler()?;
    let (mut host, said) = said_host(&[&P_STOPPED], true, &scheduler)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    STOPPED_SEEN.give(1);
    STOPPED_SEEN.opener()?.request_service();
    assert_eq!(serve(&mut host, &mut ctx).served, 1);
    assert_eq!(dues_said(&said)?.len(), 1, "the board says the due");
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    assert_eq!(host.service_due(), None, "the stop leaves no due");
    assert_eq!(dues_said(&said)?, [], "the board says none");
    scheduler.stop();
    drop(said);
    assert!(closed(host), "the host kept its board");

    // The host dropped without its stop: the board, kept by the registry, says no due.
    let scheduler = super::common::scheduler()?;
    let (mut host, said) = said_host(&[&P_DROPPED], true, &scheduler)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    DROPPED_SEEN.give(1);
    DROPPED_SEEN.opener()?.request_service();
    assert_eq!(serve(&mut host, &mut ctx).served, 1);
    assert_eq!(dues_said(&said)?.len(), 1, "the board says the due");
    let board = host.board();
    drop(host);
    assert_eq!(
        dues_said(&said)?,
        [],
        "the board outlives the host, with no due"
    );
    drop(board);
    scheduler.stop();
    Ok(())
}

static STATUS_SEEN: DueSeen = DueSeen::new();
static STATUS: Timed = Timed {
    seen: &STATUS_SEEN,
    delay: SHORT,
};
static P_STATUS: PresentModule = present("due_said", &[], &STATUS);

/// `module.status` says each module that holds a due, with its instant; none once the service
/// it caused gave none.
#[test]
fn module_status_says_each_due() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, said) = said_host(&[&P_STATUS], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    assert_eq!(dues_said(&said)?, [], "no due before a service");
    STATUS_SEEN.give(1);
    let opener = STATUS_SEEN.opener()?;
    opener.request_service();
    assert_eq!(serve(&mut host, &mut ctx).served, 1);
    let due = STATUS_SEEN.last_due().ok_or("the service gave a due")?;
    assert_eq!(
        dues_said(&said)?,
        [DueEntry {
            module: "due_said".to_owned(),
            at: due.0,
        }]
    );
    assert!(
        until(|| STATUS_SEEN.due_passed()),
        "the clock passes the due"
    );
    assert_eq!(serve(&mut host, &mut ctx).served, 1);
    assert_eq!(dues_said(&said)?, [], "the service it caused gave none");
    drop(opener);
    scheduler.stop();
    drop(said);
    assert!(closed(host), "the host kept its board");
    Ok(())
}
