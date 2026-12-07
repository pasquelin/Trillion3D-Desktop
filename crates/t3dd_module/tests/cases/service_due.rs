//! The due of service of a module (`docs/design/core.md` §3.7): a module running says when it
//! wants to be served again without a request (`RunningModule::service_due`); node S3 serves it
//! once that instant has passed, once; the due dies with its life; `module.status` says it;
//! node S3 puts the nearest due in the load of the main track, `None` in a lot without the host;
//! a pass that holds a due, or serves one, allocates nothing.

use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use super::common::{
    KeptOpener, Outcome, SPENT_LOT, TRACK, closed, commands, install_launch, journal_lines_after,
    launch_target, prepared_host, present, result, said_host, scheduler, serve, serve_in,
    switch_and_serve, until, world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, ModuleName, MonotonicClock, NanoDuration, Nanos, Rate, TrackId};
use t3dd_frame::clock::StepMode;
use t3dd_frame::conductor::{
    ConductorDrive, FrameConductor, FrameSettings, ParkWaiter, ServiceBundle, ServiceDemand,
    ServiceSource, TrackGraphs,
};
use t3dd_frame::service::ServiceTemplate;
use t3dd_frame::step::StepTemplate;
use t3dd_frame::track::{TrackRole, TrackSpec};
use t3dd_module::commands::{DueEntry, HostStatus};
use t3dd_module::{
    ChangeCause, ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleOpener, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput, StopContext,
};
use t3dd_tasks::{
    AttachedRole, BoundGraph, CoreOccupancy, ExclusiveOutcome, ExclusiveTask, GraphSpec, NodeKind,
    NodeSpec, RunInput, Scheduler, TaskContext, TaskFault,
};

/// Fixed (structure): the delay of a due the test waits to pass, short against any wait.
const SHORT: NanoDuration = NanoDuration(1_000_000);

/// Fixed (structure): the delay of a due no test reaches: an hour.
const FAR: NanoDuration = NanoDuration(3_600_000_000_000);

/// What a module of the tests that holds dues counts and keeps: the calls of its `serve`, the
/// dues it has left to give, the opener and the clock of its last preparation, and the last due
/// it gave, plus one (0: none). The witness of the tests of the dues of service, here and in
/// those of a host at rest (`service_idle`).
pub(super) struct DueSeen {
    pub(super) served: AtomicUsize,
    dues_left: AtomicUsize,
    pub(super) opener: KeptOpener,
    pub(super) clock: Mutex<Option<MonotonicClock>>,
    pub(super) last_due: AtomicU64,
}

impl DueSeen {
    pub(super) const fn new() -> Self {
        Self {
            served: AtomicUsize::new(0),
            dues_left: AtomicUsize::new(0),
            opener: KeptOpener::new(),
            clock: Mutex::new(None),
            last_due: AtomicU64::new(0),
        }
    }

    /// The calls of its `serve` so far.
    pub(super) fn served(&self) -> usize {
        self.served.load(Ordering::Relaxed)
    }

    /// Its next `count` services each give a due; the services after, none.
    fn give(&self, count: usize) {
        self.dues_left.store(count, Ordering::Relaxed);
    }

    /// The last due its `serve` gave; `None` when it gave none.
    pub(super) fn last_due(&self) -> Option<Nanos> {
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

/// The due a module of the tests gives each time it is served.
#[derive(Clone, Copy)]
pub(super) enum DueRule {
    /// While it has some left (`DueSeen::give`), `delay` after the instant it is served; none
    /// after.
    Counted(NanoDuration),
    /// Always `delay` after the instant it is served.
    After(NanoDuration),
    /// Always the instant 0 of the clock, a due already passed.
    Past,
}

/// A module whose `serve` gives the due its `rule` says. The module of the tests of the dues of
/// service, here and in those of a host at rest (`service_idle`).
pub(super) struct Timed {
    pub(super) seen: &'static DueSeen,
    pub(super) rule: DueRule,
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
            rule: self.rule,
            clock,
            due: None,
        }))
    }
}

/// The timed module prepared, then running.
struct TimedRunning {
    seen: &'static DueSeen,
    rule: DueRule,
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
        let after = |delay: NanoDuration| Nanos(self.clock.now().0.saturating_add(delay.0));
        self.due = match self.rule {
            DueRule::Counted(delay) => self
                .seen
                .dues_left
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                    left.checked_sub(1)
                })
                .is_ok()
                .then(|| after(delay)),
            DueRule::After(delay) => Some(after(delay)),
            DueRule::Past => Some(Nanos(0)),
        };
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
    rule: DueRule::Counted(SHORT),
};
static P_AGAIN: PresentModule = present("served_again", &[], &AGAIN);
static CUT_FIRST_SEEN: DueSeen = DueSeen::new();
static CUT_FIRST: Timed = Timed {
    seen: &CUT_FIRST_SEEN,
    rule: DueRule::Counted(SHORT),
};
static P_CUT_FIRST: PresentModule = present("cut_first", &[], &CUT_FIRST);
static CUT_SECOND_SEEN: DueSeen = DueSeen::new();
static CUT_SECOND: Timed = Timed {
    seen: &CUT_SECOND_SEEN,
    rule: DueRule::Counted(SHORT),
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
    rule: DueRule::Counted(SHORT),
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

/// Fixed (structure): the passes measured while a due is held and not passed.
const PASSES_HOLDING: usize = 1_000;

/// Fixed (structure): the passes measured that each serve a due passed.
const PASSES_SERVING: usize = 20;

static HELD_SEEN: DueSeen = DueSeen::new();
static HELD: Timed = Timed {
    seen: &HELD_SEEN,
    rule: DueRule::Counted(FAR),
};
static P_HELD: PresentModule = present("due_held", &[], &HELD);
static SERVED_SEEN: DueSeen = DueSeen::new();
static SERVED: Timed = Timed {
    seen: &SERVED_SEEN,
    rule: DueRule::Counted(SHORT),
};
static P_SERVED: PresentModule = present("due_served", &[], &SERVED);

/// Node S3 allocates nothing in a pass that holds a due not passed — the clock read, the pass
/// back to rest — nor in a pass that serves a due passed: the due cleared, the flag raised, the
/// module served, the due it gives again kept and written on the board, the nearest made again.
#[test]
fn a_pass_that_holds_or_serves_a_due_allocates_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_HELD, &P_SERVED], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    HELD_SEEN.give(1);
    let held = HELD_SEEN.opener()?;
    held.request_service();
    assert_eq!(serve(&mut host, &mut ctx).served, 1);
    let far = HELD_SEEN.last_due().ok_or("the service gave a due")?;
    assert_eq!(host.service_due(), Some(far));

    // A due held, not passed: each pass reads the clock and goes back to rest.
    let mut served = 0;
    let counted = allocation_counter::measure(|| {
        for _ in 0..PASSES_HOLDING {
            served += serve(&mut host, &mut ctx).served;
        }
    });
    assert_eq!(counted.count_total, 0, "{counted:?}");
    assert_eq!(served, 0, "a due not passed serves nothing");

    // A due passed at each pass: every service gives a due again.
    SERVED_SEEN.give(usize::MAX);
    let again = SERVED_SEEN.opener()?;
    again.request_service();
    assert_eq!(serve(&mut host, &mut ctx).served, 1);
    for _ in 0..PASSES_SERVING {
        assert!(
            until(|| SERVED_SEEN.due_passed()),
            "the clock passes the due"
        );
        let mut served = 0;
        let counted = allocation_counter::measure(|| {
            served = serve(&mut host, &mut ctx).served;
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        assert_eq!(served, 1, "served at its due");
    }
    assert_eq!(SERVED_SEEN.served(), PASSES_SERVING + 1);
    assert_eq!(HELD_SEEN.served(), 1, "the due far off is never served");
    let near = SERVED_SEEN.last_due().ok_or("the service gave a due")?;
    assert_eq!(host.service_due(), Some(near.min(far)));
    drop(held);
    drop(again);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static ENDED_SEEN: DueSeen = DueSeen::new();
static ENDED: Timed = Timed {
    seen: &ENDED_SEEN,
    rule: DueRule::Counted(FAR),
};
static P_ENDED: PresentModule = present("due_ended", &[], &ENDED);
static STOPPED_SEEN: DueSeen = DueSeen::new();
static STOPPED: Timed = Timed {
    seen: &STOPPED_SEEN,
    rule: DueRule::Counted(FAR),
};
static P_STOPPED: PresentModule = present("due_stopped", &[], &STOPPED);
static DROPPED_SEEN: DueSeen = DueSeen::new();
static DROPPED: Timed = Timed {
    seen: &DROPPED_SEEN,
    rule: DueRule::Counted(FAR),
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
    rule: DueRule::Counted(SHORT),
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

/// Fixed (format): the name of the graph of steps of the main track of the tests, and of its
/// node.
const IDLE_STEPS: &str = "test.idle_steps";

/// Fixed (format): the module the node of the graph of steps of the tests belongs to.
const IDLE_OWNER: ModuleName = ModuleName("test");

/// Fixed (format): the name of the main track of the tests.
const MAIN_NAME: &str = "test.main";

/// Fixed (structure): the rate of the main track of the tests, which is born paused: it plays
/// no step, any rate does.
const MAIN_HZ: u32 = 60;

/// The node of the graph of steps of the tests: it does nothing.
struct IdleStep;

impl ExclusiveTask for IdleStep {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        Ok(ExclusiveOutcome::Finish)
    }
}

/// A graph of steps of one node that does nothing, bound on `scheduler`.
fn idle_steps(scheduler: &Scheduler) -> Outcome<BoundGraph> {
    let spec = GraphSpec::new(
        IDLE_STEPS,
        vec![NodeSpec::new(
            IDLE_STEPS,
            IDLE_OWNER,
            NodeKind::Exclusive(Box::new(IdleStep)),
        )],
    );
    scheduler
        .compile_graph(spec)?
        .bind(&mut ())
        .map_err(|refused| format!("the graph of steps was not bound: {}", refused.node).into())
}

/// The facade of the tests: it asks one lot of service of the main track when asked to, lends
/// it the host when it holds one, and takes the host back when the lot comes back.
struct Lender {
    host: Option<ModuleHost>,
    asked: bool,
    back: bool,
}

impl ServiceSource for Lender {
    fn pending(&self, _track: TrackId) -> ServiceDemand {
        if self.asked {
            ServiceDemand::MODULES
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        self.asked = false;
        let mut bundle = ServiceBundle::new(track, demand);
        bundle.load = self
            .host
            .take()
            .map(|host| Box::new(host) as Box<dyn core::any::Any + Send>);
        bundle
    }

    fn give_back(&mut self, bundle: ServiceBundle) {
        if let Some(host) = bundle
            .load
            .and_then(|load| load.downcast::<ModuleHost>().ok())
        {
            self.host = Some(*host);
        }
        self.back = true;
    }
}

/// Plays one lot of service of the main track, lent what `lender` holds, until it came back.
fn one_lot(conductor: &mut FrameConductor, scheduler: &Scheduler, lender: &mut Lender) -> Outcome {
    lender.asked = true;
    lender.back = false;
    let mut failed = None;
    let came = until(
        || match conductor.cycle(scheduler, lender, scheduler.clock().now()) {
            Ok(_) => lender.back && conductor.in_flight() == 0,
            Err(error) => {
                failed = Some(error);
                true
            }
        },
    );
    match failed {
        Some(error) => Err(error.into()),
        None if came => Ok(()),
        None => Err("the lot of service never came back".into()),
    }
}

static LENT_SEEN: DueSeen = DueSeen::new();
static LENT: Timed = Timed {
    seen: &LENT_SEEN,
    rule: DueRule::Counted(FAR),
};
static P_LENT: PresentModule = present("due_lent", &[], &LENT);

/// Node S3, in a lot of the main track lent the host, puts the nearest due of the modules in the
/// load of the main track; in a lot that came without the host, it puts none there — not the
/// due of a lot before — and says it in the journal.
#[test]
fn the_service_node_writes_the_modules_due() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_LENT], true, &scheduler, &commands)?;
    let track_world = world()?;
    let recipe = host.launch_recipe(launch_target(&track_world)?, 0)?;
    let service = recipe
        .compile(
            &scheduler.graph_compiler(),
            StepTemplate::ordinary(),
            ServiceTemplate::main(Arc::clone(&commands)),
            None,
        )?
        .service
        .ok_or("the graph of service")?
        .bind()
        .map_err(|refused| refused.error)?;
    host.board().give_recipe_back(recipe);
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    LENT_SEEN.give(1);
    let opener = LENT_SEEN.opener()?;
    opener.request_service();
    assert_eq!(serve(&mut host, &mut ctx).served, 1);
    let due = LENT_SEEN.last_due().ok_or("the service gave a due")?;
    assert_eq!(host.service_due(), Some(due));

    let settings = FrameSettings::default();
    let window = core::num::NonZeroUsize::new(settings.wait_precision_window)
        .ok_or("a window of no wake")?;
    let attached =
        scheduler.attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)?;
    let waiter = Box::new(ParkWaiter::new(scheduler.clock(), NanoDuration(0), window));
    let mut conductor = FrameConductor::new(
        &settings,
        waiter,
        attached,
        &scheduler,
        ConductorDrive::Owned,
    )?;
    let spec = TrackSpec {
        name: t3dd_collections::intern(MAIN_NAME)?,
        rate: Rate::whole(MAIN_HZ),
        step_mode: StepMode::Fixed,
        paused: true,
        role: TrackRole::Authority,
    };
    let graphs = TrackGraphs {
        step: idle_steps(&scheduler)?,
        service,
        more: Vec::new(),
    };
    let track = conductor.add_track(&scheduler, spec, track_world, graphs)?;
    assert_eq!(conductor.main_track(), Some(track));
    let modules_due = |conductor: &mut FrameConductor| {
        conductor
            .main_service_load()
            .and_then(|load| load.modules_due)
    };

    // A lot lent the host: the due the module holds.
    let mut lender = Lender {
        host: Some(host),
        asked: false,
        back: false,
    };
    one_lot(&mut conductor, &scheduler, &mut lender)?;
    let host = lender.host.take().ok_or("the host came back")?;
    assert_eq!(host.service_due(), Some(due), "the due is still held");
    assert_eq!(modules_due(&mut conductor), Some(due), "node S3 wrote it");

    // A lot that came without the host: no due, not the one of the lot before, and the journal
    // says it.
    let after = t3dd_journal::newest_sequence();
    one_lot(&mut conductor, &scheduler, &mut lender)?;
    assert_eq!(modules_due(&mut conductor), None, "no due without the host");
    let said = format!(
        "module.host_not_lent: a lot of the main track {}",
        track.to_raw()
    );
    assert_eq!(journal_lines_after(after, &said)?, 1);

    drop(conductor);
    drop(opener);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}
