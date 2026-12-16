//! The works of the background a module posts in a box (`docs/design/core.md` amendment 86): the
//! end of a work comes back to its module at node S3 (`RunningModule::background_done`), its
//! service asked as it ends, at rest too; a work that ends while its module starts, waits
//! blocked or stops is handed once the module runs; a life that ends cancels its works, and no
//! end of it is ever handed to the next; a cancel never gives `Finished`, gives back what the
//! work holds, and wins over a panic; a panic gives `Interrupted`; the cases of a module are
//! bounded by `module.background_per_module`; the take allocates nothing; the commands
//! `module.background.list` and `module.background.cancel` list and cancel them.

use core::any::Any;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_base::test_support::{Lift, Outcome, held_until};
use t3dd_base::{EngineError, MonotonicClock, NO_MODULES};
use t3dd_command::{CallRequest, Registry, Status};
use t3dd_module::commands::{BackgroundCancelled, BackgroundList, HostStatus};
use t3dd_module::{
    BackgroundContext, BackgroundDone, BackgroundEnd, BackgroundStep, BackgroundTicket,
    BackgroundWork, ChangeCause, JobPriority, JobTraits, ModuleDefinition, ModuleHost,
    ModuleHostValues, ModuleState, PrepareContext, PreparedModule, PresentModule, RunningModule,
    ServiceContext,
};
use t3dd_tasks::Scheduler;
use t3dd_topology::{EnergyState, ThermalLevel};

use super::common::{
    HeldPlaces, KeptOpener, SPENT_LOT, ask, board_registry, call, closed, prepare_and_attach,
    present, rest, result, said_host, scheduler, scheduler_of_two_services, serve, serve_in,
    serve_until, switch_of, until, values, world,
};
use t3dd_module::commands::{
    ModuleBackgroundCancelCommand, ModuleBackgroundListCommand, ModuleStatusCommand,
};

/// What a module of the tests that posts works of the background sees: the opener of its last
/// preparation, its preparations, and the ends it was handed — finished, cancelled,
/// interrupted — with the value of the last work it took back.
struct Seen {
    opener: KeptOpener,
    prepared: AtomicU32,
    finished: AtomicU32,
    cancelled: AtomicU32,
    interrupted: AtomicU32,
    value: AtomicU64,
    served: AtomicU32,
}

impl Seen {
    const fn new() -> Self {
        Self {
            opener: KeptOpener::new(),
            prepared: AtomicU32::new(0),
            finished: AtomicU32::new(0),
            cancelled: AtomicU32::new(0),
            interrupted: AtomicU32::new(0),
            value: AtomicU64::new(0),
            served: AtomicU32::new(0),
        }
    }

    /// The ends handed so far.
    fn handed(&self) -> u32 {
        self.finished.load(Ordering::Acquire)
            + self.cancelled.load(Ordering::Acquire)
            + self.interrupted.load(Ordering::Acquire)
    }
}

/// What a module of the tests does at its preparation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AtPrepare {
    /// Nothing but keep its opener.
    Nothing,
    /// Posts a work that ends at once.
    Posts,
    /// The first time, posts a work that ends at once, then says itself blocked; prepared
    /// again, it runs.
    PostsThenBlocks,
}

/// A module of the tests that posts works of the background.
struct Poster {
    seen: &'static Seen,
    at_prepare: AtPrepare,
}

/// Fixed (structure): what the module that waits blocked misses.
const CARD: &str = "test.background_card";

impl ModuleDefinition for Poster {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        self.seen.prepared.fetch_add(1, Ordering::AcqRel);
        self.seen.opener.keep(context.opener());
        let again = context.take_kept().is_some();
        if self.at_prepare != AtPrepare::Nothing && !again {
            context
                .opener()
                .spawn_background(Box::new(Sum::of(21)), indivisible())?;
        }
        if self.at_prepare == AtPrepare::PostsThenBlocks && !again {
            return Err(context.blocked(
                CARD,
                t3dd_base::message!("no card of the tests yet"),
                Some(Box::new(())),
            ));
        }
        Ok(Box::new(PosterRunning { seen: self.seen }))
    }
}

/// A module of the tests running.
struct PosterRunning {
    seen: &'static Seen,
}

impl PreparedModule for PosterRunning {
    t3dd_module::installs_as_is!();
}

/// The value a work of the tests carries, read back from the work itself: a comparison of the
/// identity of its type, no copy.
fn value_of(work: Box<dyn BackgroundWork>) -> Option<u64> {
    let work: Box<dyn Any> = work;
    match work.downcast::<Sum>() {
        Ok(sum) => Some(sum.total),
        Err(work) => match work.downcast::<Waits>() {
            Ok(waits) => Some(waits.value),
            Err(work) => work.downcast::<Held>().ok().map(|held| held.value),
        },
    }
}

impl RunningModule for PosterRunning {
    t3dd_module::trims_nothing!();
    t3dd_module::stops_nothing!();

    fn background_done(&mut self, done: BackgroundDone, _ctx: &mut ServiceContext<'_>) {
        let (count, value) = match done.end {
            BackgroundEnd::Finished(work) => (&self.seen.finished, value_of(work)),
            BackgroundEnd::Cancelled(work) => (&self.seen.cancelled, value_of(work)),
            BackgroundEnd::Interrupted => (&self.seen.interrupted, None),
        };
        if let Some(value) = value {
            self.seen.value.store(value, Ordering::Release);
        }
        count.fetch_add(1, Ordering::AcqRel);
    }

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        self.seen.served.fetch_add(1, Ordering::AcqRel);
    }
}

/// A work that doubles its value in one step.
struct Sum {
    value: u64,
    total: u64,
}

impl Sum {
    fn of(value: u64) -> Self {
        Self { value, total: 0 }
    }
}

impl BackgroundWork for Sum {
    fn step(&mut self, _ctx: &BackgroundContext<'_>) -> BackgroundStep {
        self.total = self.value * 2;
        BackgroundStep::Done
    }
}

/// A work that goes on, step after step, until its gate opens or it reads its cancel.
struct Waits {
    gate: Arc<AtomicBool>,
    value: u64,
}

impl BackgroundWork for Waits {
    fn step(&mut self, ctx: &BackgroundContext<'_>) -> BackgroundStep {
        if ctx.is_cancelled() || self.gate.load(Ordering::Acquire) {
            BackgroundStep::Done
        } else {
            BackgroundStep::Continue
        }
    }
}

/// A work of one step that holds its worker until its gate opens, deaf to its cancel.
struct Held {
    entered: Arc<AtomicBool>,
    gate: Arc<AtomicBool>,
    value: u64,
}

impl BackgroundWork for Held {
    fn step(&mut self, _ctx: &BackgroundContext<'_>) -> BackgroundStep {
        self.entered.store(true, Ordering::Release);
        held_until(&self.gate);
        BackgroundStep::Done
    }
}

/// A work whose first step panics.
struct Falls;

impl BackgroundWork for Falls {
    fn step(&mut self, _ctx: &BackgroundContext<'_>) -> BackgroundStep {
        panic!("a work of the background of the test falls")
    }
}

/// A work that goes on until it reads its cancel, then panics in that step.
struct FallsOnCancel {
    value: u64,
}

impl BackgroundWork for FallsOnCancel {
    fn step(&mut self, ctx: &BackgroundContext<'_>) -> BackgroundStep {
        assert!(
            !ctx.is_cancelled(),
            "a cancelled work of the test falls ({})",
            self.value
        );
        BackgroundStep::Continue
    }
}

/// The traits of an indivisible work: its step on a worker of service, never a frame worker.
fn indivisible() -> JobTraits {
    JobTraits {
        priority: JobPriority::Normal,
        blocking: false,
        indivisible: true,
        preparation: false,
    }
}

/// The traits of a work that gives way.
fn giving_way(priority: JobPriority) -> JobTraits {
    JobTraits {
        priority,
        blocking: false,
        indivisible: false,
        preparation: false,
    }
}

/// A gate, shut.
fn gate() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

/// A host of `present`, every module asked on, running with `values`, its board published with
/// the commands `module.*`.
fn host_with(
    present: &[&'static PresentModule],
    scheduler: &Scheduler,
    values: ModuleHostValues,
) -> Outcome<(ModuleHost, Arc<Registry>)> {
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(present, NO_MODULES, values, clock)?;
    let commands = Arc::new(board_registry(&host, NO_MODULES)?);
    prepare_and_attach(&mut host, true, scheduler, &commands, clock)?;
    Ok((host, commands))
}

/// What `module.status` says of the host of `commands`.
fn status(commands: &Registry) -> Outcome<HostStatus> {
    Ok(result(commands, ModuleStatusCommand::NAME, "{}")?)
}

/// The ends of the module `name` not taken yet, as `module.status` says them.
fn ended(commands: &Registry, name: &str) -> u32 {
    status(commands).map_or(0, |status| {
        status
            .background
            .iter()
            .find(|entry| entry.module == name)
            .map_or(0, |entry| entry.background_ended)
    })
}

/// The works of the module `name` posted and not taken back, as `module.status` says them.
fn in_flight(commands: &Registry, name: &str) -> u32 {
    status(commands).map_or(0, |status| {
        status
            .background
            .iter()
            .find(|entry| entry.module == name)
            .map_or(0, |entry| entry.background_in_flight)
    })
}

/// Stops the host, then the scheduler, the openers the modules of `seen` kept let go: whether
/// the board went with the host, nothing left holding it — the openers and the registry of the
/// test dropped before.
fn end_of_test(
    mut host: ModuleHost,
    ctx: &mut ServiceContext<'_>,
    scheduler: Scheduler,
    seen: &[&Seen],
) -> bool {
    host.stop_all(ctx, ChangeCause::HostStop);
    for seen in seen {
        drop(seen.opener.take());
    }
    scheduler.stop();
    closed(host)
}

static HANDED_SEEN: Seen = Seen::new();
static HANDED: Poster = Poster {
    seen: &HANDED_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_HANDED: PresentModule = present("bg_handed", &[], &HANDED);

/// A work posted from a thread of the module ends: its end asks the service of the module, and
/// the next service point hands it, `Finished`, the work its own result (fault planted: the push
/// without the wake; the wait for the hand ends at its deadline).
#[test]
fn a_finished_work_is_handed_at_the_next_service() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_HANDED], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let opener = HANDED_SEEN.opener.take()?;
    opener.spawn_background(Box::new(Sum::of(4)), indivisible())?;
    assert!(
        until(|| {
            serve(&mut host, &mut ctx);
            HANDED_SEEN.handed() > 0
        }),
        "the end was never handed"
    );
    assert_eq!(HANDED_SEEN.finished.load(Ordering::Acquire), 1);
    assert_eq!(HANDED_SEEN.value.load(Ordering::Acquire), 8);
    assert_eq!(status(&commands)?.background_posted, 1);
    drop((opener, commands));
    assert!(end_of_test(host, &mut ctx, scheduler, &[&HANDED_SEEN]));
    Ok(())
}

static RESTING_SEEN: Seen = Seen::new();
static RESTING: Poster = Poster {
    seen: &RESTING_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_RESTING: PresentModule = present("bg_resting", &[], &RESTING);

/// At rest, a work that ends wakes the conductor by the word of demand, once: one service point
/// takes its end, and the host is at rest again — nobody asked the work whether it ended (fault
/// planted: a wake by a question at each lot; the lots of service at rest are counted: one).
#[test]
fn a_finished_work_wakes_a_resting_conductor() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_RESTING], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let opener = RESTING_SEEN.opener.take()?;
    let (entered, open) = (Arc::new(AtomicBool::new(false)), gate());
    let opened = Lift::releasing(&open);
    opener.spawn_background(
        Box::new(Held {
            entered: Arc::clone(&entered),
            gate: Arc::clone(&open),
            value: 3,
        }),
        indivisible(),
    )?;
    assert!(until(|| entered.load(Ordering::Acquire)));
    // The work runs: nothing is asked of the host meanwhile.
    for _ in 0..10 {
        assert!(!host.board().pending(), "a running work asks a lot");
        serve(&mut host, &mut ctx);
    }
    drop(opened);
    assert!(
        until(|| host.board().pending()),
        "the end never woke the conductor"
    );
    let mut lots = 0;
    while host.board().pending() {
        serve(&mut host, &mut ctx);
        lots += 1;
    }
    assert_eq!(lots, 1, "the lots of service its end took");
    assert_eq!(RESTING_SEEN.finished.load(Ordering::Acquire), 1);
    assert_eq!(RESTING_SEEN.value.load(Ordering::Acquire), 3);
    for _ in 0..10 {
        serve(&mut host, &mut ctx);
        assert!(!host.board().pending(), "the host left its rest");
    }
    drop((opener, commands));
    assert!(end_of_test(host, &mut ctx, scheduler, &[&RESTING_SEEN]));
    Ok(())
}

static INSTALLED_SEEN: Seen = Seen::new();
static INSTALLED: Poster = Poster {
    seen: &INSTALLED_SEEN,
    at_prepare: AtPrepare::Posts,
};
static P_INSTALLED: PresentModule = present("bg_installed", &[], &INSTALLED);

/// A work posted by the preparation ends before the installation, its module starting: nothing
/// is asked then; the publication of the module on looks at its ends, and the pass that installs
/// it hands the end, once (fault planted: the look at the queue at the passage on taken out).
#[test]
fn a_work_ended_during_installation_is_handed_once_running() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_INSTALLED], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(
        until(|| ended(&commands, "bg_installed") == 1),
        "the work never ended"
    );
    assert_eq!(
        host.board().state_of("bg_installed"),
        Some(ModuleState::Starting)
    );
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        INSTALLED_SEEN.handed() > 0
    }));
    assert!(rest(&mut host, &mut ctx));
    assert_eq!(INSTALLED_SEEN.finished.load(Ordering::Acquire), 1);
    assert_eq!(INSTALLED_SEEN.value.load(Ordering::Acquire), 42);
    drop(commands);
    assert!(end_of_test(host, &mut ctx, scheduler, &[&INSTALLED_SEEN]));
    Ok(())
}

static BLOCKED_SEEN: Seen = Seen::new();
static BLOCKED: Poster = Poster {
    seen: &BLOCKED_SEEN,
    at_prepare: AtPrepare::PostsThenBlocks,
};
static P_BLOCKED: PresentModule = present("bg_blocked", &[], &BLOCKED);

/// A work posted by a preparation that then says itself blocked ends while its module waits: its
/// end asks nothing — asking the service of a module blocked would post its preparation again —;
/// prepared again on its own request, the module runs and is handed the end, once (fault planted:
/// the end that raises the service of a module blocked and posts its preparation again).
#[test]
fn a_work_ended_while_blocked_is_handed_once_running() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_BLOCKED], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    let blocked = Some(ModuleState::Blocked { capability: CARD });
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "bg_blocked",
        ModuleState::Blocked { capability: CARD }
    ));
    assert!(
        until(|| ended(&commands, "bg_blocked") == 1),
        "the work never ended"
    );
    for _ in 0..5 {
        serve(&mut host, &mut ctx);
        assert_eq!(host.board().state_of("bg_blocked"), blocked);
    }
    assert_eq!(BLOCKED_SEEN.prepared.load(Ordering::Acquire), 1);
    assert_eq!(BLOCKED_SEEN.handed(), 0);
    BLOCKED_SEEN.opener.take()?.request_service();
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "bg_blocked",
        ModuleState::On
    ));
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        BLOCKED_SEEN.handed() > 0
    }));
    assert!(rest(&mut host, &mut ctx));
    assert_eq!(BLOCKED_SEEN.prepared.load(Ordering::Acquire), 2);
    assert_eq!(BLOCKED_SEEN.finished.load(Ordering::Acquire), 1);
    drop(commands);
    assert!(end_of_test(host, &mut ctx, scheduler, &[&BLOCKED_SEEN]));
    Ok(())
}

static STOPPING_SEEN: Seen = Seen::new();
static STOPPING_BASE: Poster = Poster {
    seen: &STOPPING_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static STOPPING_TOP_SEEN: Seen = Seen::new();
static STOPPING_TOP: Poster = Poster {
    seen: &STOPPING_TOP_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_STOPPING_BASE: PresentModule = present("bg_stopping_base", &[], &STOPPING_BASE);
static P_STOPPING_TOP: PresentModule =
    present("bg_stopping_top", &["bg_stopping_base"], &STOPPING_TOP);

/// A work ends while its module stops — its stop put off by a spent lot —: nothing is asked; a
/// switch-on undoes the stop and the module is on again, a publication of its state on that is no
/// installation: it looks at its ends, and the end is handed once (fault planted: the look made by
/// the installation alone, never by the publication of the state; the end waits without a wake).
#[test]
fn a_work_ended_while_stopping_is_handed_once_on_again() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_STOPPING_BASE, &P_STOPPING_TOP], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "bg_stopping_top",
        ModuleState::On
    ));
    assert!(rest(&mut host, &mut ctx));
    let opener = STOPPING_SEEN.opener.take()?;
    let open = gate();
    let opened = Lift::releasing(&open);
    opener.spawn_background(
        Box::new(Waits {
            gate: Arc::clone(&open),
            value: 5,
        }),
        giving_way(JobPriority::Normal),
    )?;
    drop(
        host.board()
            .request("bg_stopping_base", switch_of(false, true, 51))?,
    );
    serve_in(&mut host, &mut ctx, SPENT_LOT);
    assert_eq!(
        host.board().state_of("bg_stopping_base"),
        Some(ModuleState::Stopping)
    );
    drop(opened);
    assert!(
        until(|| ended(&commands, "bg_stopping_base") == 1),
        "the work never ended"
    );
    assert_eq!(STOPPING_SEEN.handed(), 0);
    drop(
        host.board()
            .request("bg_stopping_base", switch_of(true, false, 52))?,
    );
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        STOPPING_SEEN.handed() > 0
    }));
    assert_eq!(
        host.board().state_of("bg_stopping_base"),
        Some(ModuleState::On)
    );
    assert_eq!(STOPPING_SEEN.finished.load(Ordering::Acquire), 1);
    assert_eq!(STOPPING_SEEN.value.load(Ordering::Acquire), 5);
    drop((opener, commands));
    assert!(end_of_test(
        host,
        &mut ctx,
        scheduler,
        &[&STOPPING_SEEN, &STOPPING_TOP_SEEN]
    ));
    Ok(())
}

/// The values of a host whose modules hold `cases` works of the background at once.
fn holding(cases: u32) -> ModuleHostValues {
    ModuleHostValues {
        background_per_module: usize::try_from(cases)
            .ok()
            .and_then(core::num::NonZeroUsize::new)
            .unwrap_or(core::num::NonZeroUsize::MIN),
        ..values()
    }
}

static UNPLAYED_SEEN: Seen = Seen::new();
static UNPLAYED: Poster = Poster {
    seen: &UNPLAYED_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_UNPLAYED: PresentModule = present("bg_unplayed", &[], &UNPLAYED);

/// A work never stepped when its life ends — the one worker of service held — is let go by the
/// scheduler unplayed, cancelled; its job pushes an end let go all the same, and its case comes
/// back: the next life posts in the one case of its shelf (`core.md` amendment 86 point 6 (d);
/// fault planted: the fall of a life ended that pushes nothing; the case stays taken and the next
/// life is refused `module.background_busy`).
#[test]
fn a_work_cancelled_before_any_step_after_its_life_ended_gives_back_its_case() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = host_with(&[&P_UNPLAYED], &scheduler, holding(1))?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let places = HeldPlaces::default();
    let let_go = Lift::releasing(places.let_go());
    places.hold(&scheduler, 1)?;
    assert!(until(|| places.started() == 1));
    let opener = UNPLAYED_SEEN.opener.take()?;
    opener.spawn_background(Box::new(Sum::of(1)), indivisible())?;
    drop(opener);
    ask(&host, "bg_unplayed", false, 61)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "bg_unplayed",
        ModuleState::Off
    ));
    drop(let_go);
    assert!(
        until(|| ended(&commands, "bg_unplayed") == 1),
        "the job let go pushed no end"
    );
    ask(&host, "bg_unplayed", true, 62)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "bg_unplayed",
        ModuleState::On
    ));
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        in_flight(&commands, "bg_unplayed") == 0
    }));
    let opener = UNPLAYED_SEEN.opener.take()?;
    opener.spawn_background(Box::new(Sum::of(2)), indivisible())?;
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        UNPLAYED_SEEN.handed() > 0
    }));
    assert_eq!(UNPLAYED_SEEN.finished.load(Ordering::Acquire), 1);
    assert_eq!(UNPLAYED_SEEN.value.load(Ordering::Acquire), 4);
    assert!(status(&commands)?.background_dropped >= 1);
    drop((opener, commands));
    assert!(end_of_test(host, &mut ctx, scheduler, &[&UNPLAYED_SEEN]));
    Ok(())
}

static ENDED_LIFE_SEEN: Seen = Seen::new();
static ENDED_LIFE: Poster = Poster {
    seen: &ENDED_LIFE_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_ENDED_LIFE: PresentModule = present("bg_ended_life", &[], &ENDED_LIFE);

/// A work whose step runs across the end of its life and the start of the next pushes the end
/// of the life that posted it: node S3 gives its case back without handing it to the next life
/// (fault planted: the comparison of the life taken out; the next life receives the end of the
/// former).
#[test]
fn a_work_of_an_ended_life_is_never_handed() -> Outcome {
    // The work holds a worker of service across the next preparation: two of them.
    let scheduler = scheduler_of_two_services()?;
    let (mut host, commands) = said_host(&[&P_ENDED_LIFE], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let opener = ENDED_LIFE_SEEN.opener.take()?;
    let (entered, open) = (Arc::new(AtomicBool::new(false)), gate());
    let opened = Lift::releasing(&open);
    opener.spawn_background(
        Box::new(Held {
            entered: Arc::clone(&entered),
            gate: Arc::clone(&open),
            value: 9,
        }),
        indivisible(),
    )?;
    drop(opener);
    assert!(until(|| entered.load(Ordering::Acquire)));
    ask(&host, "bg_ended_life", false, 71)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "bg_ended_life",
        ModuleState::Off
    ));
    ask(&host, "bg_ended_life", true, 72)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "bg_ended_life",
        ModuleState::On
    ));
    drop(opened);
    assert!(
        until(|| ended(&commands, "bg_ended_life") == 1),
        "the work never ended"
    );
    // Nothing else asks the next life: the end of the former asks its pass itself.
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        in_flight(&commands, "bg_ended_life") == 0
    }));
    assert_eq!(ENDED_LIFE_SEEN.handed(), 0, "the next life took an end");
    // Its pass came for that end alone, which it did not hand: no `serve` (`core.md` amendment
    // 88 point 8).
    assert_eq!(ENDED_LIFE_SEEN.served.load(Ordering::Acquire), 0);
    assert!(status(&commands)?.background_dropped >= 1);
    drop(commands);
    assert!(end_of_test(host, &mut ctx, scheduler, &[&ENDED_LIFE_SEEN]));
    Ok(())
}

static PAUSED_SEEN: Seen = Seen::new();
static PAUSED: Poster = Poster {
    seen: &PAUSED_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_PAUSED: PresentModule = present("bg_paused", &[], &PAUSED);

/// An energy state at `thermal`.
fn energy(thermal: ThermalLevel) -> EnergyState {
    EnergyState {
        low_power: Some(false),
        thermal: Some(thermal),
        absent: Vec::new(),
    }
}

/// The stop of a module cancels the works of its life: a work of priority `Background` paused
/// for energy is resumed by its cancel, lets its case go, and the next life posts in the one case
/// of its shelf, a list of the works running all along (fault planted: the walk of the cases taken
/// out, or a case a list holds passed; the work paused keeps its case, and the next life is
/// refused `module.background_busy`).
#[test]
fn stopping_cancels_the_works_of_the_life() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = host_with(&[&P_PAUSED], &scheduler, holding(1))?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    scheduler.set_energy_state(&energy(ThermalLevel::Hot));
    let opener = PAUSED_SEEN.opener.take()?;
    opener.spawn_background(
        Box::new(Waits {
            gate: gate(),
            value: 0,
        }),
        giving_way(JobPriority::Background),
    )?;
    drop(opener);
    assert!(until(|| scheduler.status().jobs.paused == 1));
    // A list that runs while the module stops holds each case an instant: the stop still cancels
    // the work it holds.
    let listed = AtomicBool::new(false);
    let stopped = std::thread::scope(|scope| {
        let lister = scope.spawn(|| {
            while !listed.load(Ordering::Acquire) {
                let _: Result<BackgroundList, _> =
                    result(&commands, ModuleBackgroundListCommand::NAME, "{}");
            }
        });
        let lifted = Lift::releasing(&listed);
        let stopped = ask(&host, "bg_paused", false, 81)
            .map(|()| serve_until(&mut host, &mut ctx, "bg_paused", ModuleState::Off));
        drop(lifted);
        let _ = lister.join();
        stopped
    })?;
    assert!(stopped);
    ask(&host, "bg_paused", true, 82)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "bg_paused",
        ModuleState::On
    ));
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        in_flight(&commands, "bg_paused") == 0
    }));
    let opener = PAUSED_SEEN.opener.take()?;
    opener.spawn_background(Box::new(Sum::of(6)), indivisible())?;
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        PAUSED_SEEN.handed() > 0
    }));
    assert_eq!(PAUSED_SEEN.value.load(Ordering::Acquire), 12);
    scheduler.set_energy_state(&energy(ThermalLevel::Cool));
    drop((opener, commands));
    assert!(end_of_test(host, &mut ctx, scheduler, &[&PAUSED_SEEN]));
    Ok(())
}

static NEVER_FINISHED_SEEN: Seen = Seen::new();
static NEVER_FINISHED: Poster = Poster {
    seen: &NEVER_FINISHED_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_NEVER_FINISHED: PresentModule = present("bg_never_finished", &[], &NEVER_FINISHED);

/// A work deaf to its cancel answers `Done` after it: its ticket cancelled, its end is
/// `Cancelled`, never `Finished` (fault planted: `Done` after the cancel handed `Finished`).
#[test]
fn a_cancelled_ticket_never_gives_finished() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_NEVER_FINISHED], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let opener = NEVER_FINISHED_SEEN.opener.take()?;
    let (entered, open) = (Arc::new(AtomicBool::new(false)), gate());
    let opened = Lift::releasing(&open);
    let ticket = opener.spawn_background(
        Box::new(Held {
            entered: Arc::clone(&entered),
            gate: Arc::clone(&open),
            value: 10,
        }),
        indivisible(),
    )?;
    assert!(until(|| entered.load(Ordering::Acquire)));
    assert!(opener.cancel_background(ticket));
    drop(opened);
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        NEVER_FINISHED_SEEN.handed() > 0
    }));
    assert_eq!(NEVER_FINISHED_SEEN.finished.load(Ordering::Acquire), 0);
    assert_eq!(NEVER_FINISHED_SEEN.cancelled.load(Ordering::Acquire), 1);
    assert_eq!(NEVER_FINISHED_SEEN.value.load(Ordering::Acquire), 10);
    assert!(!opener.cancel_background(ticket), "its end was handed");
    drop((opener, commands));
    assert!(end_of_test(
        host,
        &mut ctx,
        scheduler,
        &[&NEVER_FINISHED_SEEN]
    ));
    Ok(())
}

static GIVES_BACK_SEEN: Seen = Seen::new();
static GIVES_BACK: Poster = Poster {
    seen: &GIVES_BACK_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_GIVES_BACK: PresentModule = present("bg_gives_back", &[], &GIVES_BACK);

/// A work cancelled before its first step — the one worker of service held — is let go
/// unplayed: its module takes it back whole in `Cancelled`, its value as it was given (fault
/// planted: `Cancelled` without the box).
#[test]
fn a_cancelled_work_gives_back_what_it_holds() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_GIVES_BACK], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let places = HeldPlaces::default();
    let let_go = Lift::releasing(places.let_go());
    places.hold(&scheduler, 1)?;
    assert!(until(|| places.started() == 1));
    let opener = GIVES_BACK_SEEN.opener.take()?;
    let ticket = opener.spawn_background(Box::new(Sum::of(33)), indivisible())?;
    assert!(opener.cancel_background(ticket));
    drop(let_go);
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        GIVES_BACK_SEEN.handed() > 0
    }));
    assert_eq!(GIVES_BACK_SEEN.cancelled.load(Ordering::Acquire), 1);
    // Never stepped: its total is still 0.
    assert_eq!(GIVES_BACK_SEEN.value.load(Ordering::Acquire), 0);
    drop((opener, commands));
    assert!(end_of_test(host, &mut ctx, scheduler, &[&GIVES_BACK_SEEN]));
    Ok(())
}

static FALLS_CANCELLED_SEEN: Seen = Seen::new();
static FALLS_CANCELLED: Poster = Poster {
    seen: &FALLS_CANCELLED_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_FALLS_CANCELLED: PresentModule = present("bg_falls_cancelled", &[], &FALLS_CANCELLED);

/// A work that panics in the step that reads its cancel ends `Cancelled`, what it holds given
/// back: the cancel wins over the panic for its module (fault planted: the panic that wins over
/// the cancel).
#[test]
fn a_cancelled_work_that_panics_ends_cancelled() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_FALLS_CANCELLED], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let opener = FALLS_CANCELLED_SEEN.opener.take()?;
    let ticket = opener.spawn_background(
        Box::new(FallsOnCancel { value: 4 }),
        giving_way(JobPriority::Normal),
    )?;
    assert!(opener.cancel_background(ticket));
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        FALLS_CANCELLED_SEEN.handed() > 0
    }));
    assert_eq!(FALLS_CANCELLED_SEEN.cancelled.load(Ordering::Acquire), 1);
    assert_eq!(FALLS_CANCELLED_SEEN.interrupted.load(Ordering::Acquire), 0);
    drop((opener, commands));
    assert!(end_of_test(
        host,
        &mut ctx,
        scheduler,
        &[&FALLS_CANCELLED_SEEN]
    ));
    Ok(())
}

static FALLS_SEEN: Seen = Seen::new();
static FALLS: Poster = Poster {
    seen: &FALLS_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_FALLS: PresentModule = present("bg_falls", &[], &FALLS);

/// A work whose step panics ends `Interrupted`: its job falls without its end and pushes one all
/// the same, so that its case comes back; `module.status` counts it (fault planted: the fall
/// without `Done` that pushes nothing; the case is never given back).
#[test]
fn a_panicking_work_gives_interrupted() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = host_with(&[&P_FALLS], &scheduler, holding(1))?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let opener = FALLS_SEEN.opener.take()?;
    opener.spawn_background(Box::new(Falls), indivisible())?;
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        FALLS_SEEN.handed() > 0
    }));
    assert_eq!(FALLS_SEEN.interrupted.load(Ordering::Acquire), 1);
    assert_eq!(status(&commands)?.background_interrupted, 1);
    // Its case came back: the one case of the shelf takes the next post.
    opener.spawn_background(Box::new(Sum::of(5)), indivisible())?;
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        FALLS_SEEN.handed() > 1
    }));
    drop((opener, commands));
    assert!(end_of_test(host, &mut ctx, scheduler, &[&FALLS_SEEN]));
    Ok(())
}

static CAPPED_SEEN: Seen = Seen::new();
static CAPPED: Poster = Poster {
    seen: &CAPPED_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_CAPPED: PresentModule = present("bg_capped", &[], &CAPPED);

/// Fixed (structure): the cases of the shelf of the test of the cap.
const CAP: u32 = 3;

/// Past `module.background_per_module` works held, a post is refused `module.background_busy`,
/// the work dropped and counted; the ends taken, the cases come back, and the shelf holds exactly
/// as many again: its queue of the ends never full at the exact capacity.
#[test]
fn the_cap_per_module_refuses_with_busy() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = host_with(&[&P_CAPPED], &scheduler, holding(CAP))?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let opener = CAPPED_SEEN.opener.take()?;
    for round in 1..=2_u32 {
        let places = HeldPlaces::default();
        let let_go = Lift::releasing(places.let_go());
        places.hold(&scheduler, 1)?;
        assert!(until(|| places.started() == 1));
        for _ in 0..CAP {
            opener.spawn_background(Box::new(Sum::of(1)), indivisible())?;
        }
        let refused = opener.spawn_background(Box::new(Sum::of(1)), indivisible());
        assert_eq!(
            refused.map(drop).map_err(|error| error.code),
            Err(t3dd_module::codes::BACKGROUND_BUSY)
        );
        drop(let_go);
        assert!(until(|| ended(&commands, "bg_capped") == CAP));
        assert!(until(|| {
            serve(&mut host, &mut ctx);
            CAPPED_SEEN.handed() == CAP * round
        }));
        assert_eq!(in_flight(&commands, "bg_capped"), 0);
    }
    let status = status(&commands)?;
    assert_eq!(status.background_refused, 2);
    assert_eq!(status.background_posted, u64::from(CAP * 2));
    drop((opener, commands));
    assert!(end_of_test(host, &mut ctx, scheduler, &[&CAPPED_SEEN]));
    Ok(())
}

static DOWNCAST_SEEN: Seen = Seen::new();
static DOWNCAST: Poster = Poster {
    seen: &DOWNCAST_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_DOWNCAST: PresentModule = present("bg_downcast", &[], &DOWNCAST);

/// The work finished is its result: the module takes it back in its own type by `downcast`, a
/// comparison of the identity of its type, without a second box nor a copy; a work of another
/// type is refused by the same comparison.
#[test]
fn a_finished_work_downcasts_to_its_type() -> Outcome {
    let work: Box<dyn BackgroundWork> = Box::new(Sum {
        value: 7,
        total: 14,
    });
    let any: Box<dyn Any> = work;
    let any = match any.downcast::<Waits>() {
        Ok(_) => return Err("a sum taken back as another type".into()),
        Err(any) => any,
    };
    let sum = any
        .downcast::<Sum>()
        .map_err(|_| "the sum is not taken back")?;
    assert_eq!((sum.value, sum.total), (7, 14));
    // And through a host: the value read in the work handed.
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_DOWNCAST], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let opener = DOWNCAST_SEEN.opener.take()?;
    opener.spawn_background(Box::new(Sum::of(50)), indivisible())?;
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        DOWNCAST_SEEN.handed() > 0
    }));
    assert_eq!(DOWNCAST_SEEN.value.load(Ordering::Acquire), 100);
    drop((opener, commands));
    assert!(end_of_test(host, &mut ctx, scheduler, &[&DOWNCAST_SEEN]));
    Ok(())
}

static UNALLOCATED_SEEN: Seen = Seen::new();
static UNALLOCATED: Poster = Poster {
    seen: &UNALLOCATED_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_UNALLOCATED: PresentModule = present("bg_unallocated", &[], &UNALLOCATED);

/// Fixed (structure): the takes the test of allocations measures.
const TAKES: u32 = 4;

/// The take of an end at node S3 allocates nothing: the end popped, its case tried and given
/// back, the box handed to the module, which keeps nothing of it, then its `serve`.
#[test]
fn taking_a_finished_work_allocates_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_UNALLOCATED], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let opener = UNALLOCATED_SEEN.opener.take()?;
    // The first post makes the shelf: its room is made once, before the measure.
    opener.spawn_background(Box::new(Sum::of(1)), indivisible())?;
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        UNALLOCATED_SEEN.handed() == 1
    }));
    for take in 1..=TAKES {
        opener.spawn_background(Box::new(Sum::of(u64::from(take))), indivisible())?;
        assert!(until(|| host.board().pending()));
        let mut served = 0;
        let counted = allocation_counter::measure(|| {
            served = serve(&mut host, &mut ctx).served;
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        assert_eq!(served, 1);
        assert_eq!(UNALLOCATED_SEEN.handed(), take + 1);
    }
    drop((opener, commands));
    assert!(end_of_test(host, &mut ctx, scheduler, &[&UNALLOCATED_SEEN]));
    Ok(())
}

static LISTED_SEEN: Seen = Seen::new();
static LISTED: Poster = Poster {
    seen: &LISTED_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_LISTED: PresentModule = present("bg_listed", &[], &LISTED);

/// `module.background.list` names each work held: its module, its ticket, its name, its traits,
/// its state in the scheduler (queued while the one worker of service is held); a module named
/// alone; a module unknown refused.
#[test]
fn background_list_names_each_work() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_LISTED], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let places = HeldPlaces::default();
    let let_go = Lift::releasing(places.let_go());
    places.hold(&scheduler, 1)?;
    assert!(until(|| places.started() == 1));
    let opener = LISTED_SEEN.opener.take()?;
    opener.spawn_background(Box::new(Sum::of(1)), indivisible())?;
    opener.spawn_background(
        Box::new(Sum::of(2)),
        JobTraits {
            priority: JobPriority::Interactive,
            ..indivisible()
        },
    )?;
    let list: BackgroundList = result(&commands, ModuleBackgroundListCommand::NAME, "{}")?;
    assert_eq!(list.works.len(), 2, "{list:?}");
    for work in &list.works {
        assert_eq!(work.module, "bg_listed");
        assert!(work.name.ends_with("Sum"), "{work:?}");
        assert!(work.indivisible && !work.blocking, "{work:?}");
        assert_eq!(work.state, "queued", "{work:?}");
        assert!(!work.cancelled);
    }
    assert_eq!(
        list.works
            .iter()
            .map(|work| work.priority.as_str())
            .collect::<Vec<_>>(),
        ["normal", "interactive"]
    );
    assert_ne!(list.works[0].sequence, list.works[1].sequence);
    let named: BackgroundList = result(
        &commands,
        ModuleBackgroundListCommand::NAME,
        r#"{"module":"bg_listed"}"#,
    )?;
    // The two lists are read one after the other: the age of a work may have grown between.
    let aged_alike = |list: &BackgroundList| {
        let mut list = list.clone();
        for work in &mut list.works {
            work.age_ms = 0;
        }
        list
    };
    assert_eq!(aged_alike(&named), aged_alike(&list));
    // Read second, the list of the module never says a work younger than the first list did.
    for (first, second) in list.works.iter().zip(&named.works) {
        assert!(second.age_ms >= first.age_ms, "{first:?} then {second:?}");
    }
    let unknown = call(
        &commands,
        CallRequest::json(
            ModuleBackgroundListCommand::NAME,
            r#"{"module":"bg_nobody"}"#,
        ),
    )?;
    assert_eq!(unknown.error_code(), Some(t3dd_module::codes::UNKNOWN));
    drop(let_go);
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        LISTED_SEEN.handed() == 2
    }));
    let list: BackgroundList = result(&commands, ModuleBackgroundListCommand::NAME, "{}")?;
    assert!(list.works.is_empty(), "{list:?}");
    drop((opener, commands));
    assert!(end_of_test(host, &mut ctx, scheduler, &[&LISTED_SEEN]));
    Ok(())
}

static CANCELLED_SEEN: Seen = Seen::new();
static CANCELLED: Poster = Poster {
    seen: &CANCELLED_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_CANCELLED: PresentModule = present("bg_cancelled", &[], &CANCELLED);

/// `module.background.cancel` cancels a work by its ticket, as the module would: its end comes
/// back `Cancelled`; a ticket no longer held answers false.
#[test]
fn background_cancel_by_command_gives_cancelled() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_CANCELLED], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let opener = CANCELLED_SEEN.opener.take()?;
    let ticket: BackgroundTicket = opener.spawn_background(
        Box::new(Waits {
            gate: gate(),
            value: 2,
        }),
        giving_way(JobPriority::Normal),
    )?;
    let list: BackgroundList = result(&commands, ModuleBackgroundListCommand::NAME, "{}")?;
    let work = list.works.first().ok_or("the work is listed")?;
    let args = format!(
        r#"{{"module":"bg_cancelled","case":{},"sequence":{}}}"#,
        work.case, work.sequence
    );
    let answer: BackgroundCancelled =
        result(&commands, ModuleBackgroundCancelCommand::NAME, &args)?;
    assert!(answer.cancelled);
    assert_eq!(in_flight(&commands, "bg_cancelled"), 1);
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        CANCELLED_SEEN.handed() > 0
    }));
    assert_eq!(CANCELLED_SEEN.cancelled.load(Ordering::Acquire), 1);
    assert_eq!(CANCELLED_SEEN.value.load(Ordering::Acquire), 2);
    let again = call(
        &commands,
        CallRequest::json(ModuleBackgroundCancelCommand::NAME, &args),
    )?;
    assert_eq!(again.status, Status::Unchanged, "{again:?}");
    assert_eq!(
        again
            .result_as::<BackgroundCancelled>()
            .map(|answer| answer.cancelled),
        Some(false)
    );
    assert!(!opener.cancel_background(ticket));
    drop((opener, commands));
    assert!(end_of_test(host, &mut ctx, scheduler, &[&CANCELLED_SEEN]));
    Ok(())
}

static SPENT_SEEN: Seen = Seen::new();
static SPENT: Poster = Poster {
    seen: &SPENT_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_SPENT: PresentModule = present("bg_spent", &[], &SPENT);

/// An end handed in a lot whose share runs out right after: the `serve` that follows a handed
/// end comes at the next lot, never lost with the share (fault planted: the share spent after an
/// end asks the ends again alone; the next lot finds none and skips the `serve`).
#[test]
fn a_serve_after_an_end_handed_survives_a_spent_share() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_SPENT], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let opener = SPENT_SEEN.opener.take()?;
    opener.spawn_background(Box::new(Sum::of(3)), indivisible())?;
    assert!(until(|| ended(&commands, "bg_spent") == 1));
    serve_in(&mut host, &mut ctx, SPENT_LOT);
    assert_eq!(SPENT_SEEN.handed(), 1, "the end is handed in the spent lot");
    assert_eq!(SPENT_SEEN.served.load(Ordering::Acquire), 0);
    assert!(host.board().pending(), "the next lot is asked");
    serve(&mut host, &mut ctx);
    assert_eq!(
        SPENT_SEEN.served.load(Ordering::Acquire),
        1,
        "the serve after the end came at the next lot"
    );
    drop((opener, commands));
    assert!(end_of_test(host, &mut ctx, scheduler, &[&SPENT_SEEN]));
    Ok(())
}

static DROPPED_HOST_SEEN: Seen = Seen::new();
static DROPPED_HOST: Poster = Poster {
    seen: &DROPPED_HOST_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_DROPPED_HOST: PresentModule = present("bg_dropped_host", &[], &DROPPED_HOST);

/// A host dropped without its stop cancels the works still running: a work that would go on for
/// ever reads its cancel and ends, its job lets the board go, and the module is handed nothing
/// (`core.md` amendment 88 point 5; fault planted: the close that only drops the ends waiting; the
/// work runs on and holds the board).
#[test]
fn a_host_dropped_cancels_its_works_running() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_DROPPED_HOST], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let opener = DROPPED_HOST_SEEN.opener.take()?;
    opener.spawn_background(
        Box::new(Waits {
            gate: gate(),
            value: 1,
        }),
        giving_way(JobPriority::Normal),
    )?;
    assert!(until(|| in_flight(&commands, "bg_dropped_host") == 1));
    drop((opener, commands));
    // Dropped without its stop: its works are cancelled, none handed.
    assert!(
        closed(host),
        "a work running held the board of a host dropped"
    );
    assert_eq!(DROPPED_HOST_SEEN.handed(), 0);
    scheduler.stop();
    Ok(())
}

/// A work of one step per call that counts its steps and goes on until its gate opens, deaf to
/// its cancel.
struct Counted {
    steps: Arc<AtomicU32>,
    gate: Arc<AtomicBool>,
}

impl BackgroundWork for Counted {
    fn step(&mut self, _ctx: &BackgroundContext<'_>) -> BackgroundStep {
        self.steps.fetch_add(1, Ordering::AcqRel);
        if self.gate.load(Ordering::Acquire) {
            BackgroundStep::Done
        } else {
            BackgroundStep::Continue
        }
    }
}

static IDLE_QUEUED_SEEN: Seen = Seen::new();
static IDLE_QUEUED: Poster = Poster {
    seen: &IDLE_QUEUED_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_IDLE_QUEUED: PresentModule = present("bg_idle_queued", &[], &IDLE_QUEUED);

/// A cancel at rest of a work in queue — the one worker of service held — answers true: the work
/// never steps, and its end comes back `Cancelled`, whole (`core.md` amendment 100 point 1; fault
/// planted: the gate never closed, the cancel answering false; the work in queue runs and ends
/// `Finished`).
#[test]
fn an_idle_cancel_cancels_a_queued_work() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_IDLE_QUEUED], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let places = HeldPlaces::default();
    let let_go = Lift::releasing(places.let_go());
    places.hold(&scheduler, 1)?;
    assert!(until(|| places.started() == 1));
    let opener = IDLE_QUEUED_SEEN.opener.take()?;
    let ticket = opener.spawn_background(Box::new(Sum::of(33)), indivisible())?;
    assert!(opener.cancel_background_idle(ticket));
    drop(let_go);
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        IDLE_QUEUED_SEEN.handed() > 0
    }));
    assert_eq!(IDLE_QUEUED_SEEN.finished.load(Ordering::Acquire), 0);
    assert_eq!(IDLE_QUEUED_SEEN.cancelled.load(Ordering::Acquire), 1);
    // Never stepped: its total is still 0.
    assert_eq!(IDLE_QUEUED_SEEN.value.load(Ordering::Acquire), 0);
    assert!(!opener.cancel_background_idle(ticket), "its end was handed");
    drop((opener, commands));
    assert!(end_of_test(host, &mut ctx, scheduler, &[&IDLE_QUEUED_SEEN]));
    Ok(())
}

static IDLE_RAN_SEEN: Seen = Seen::new();
static IDLE_RAN: Poster = Poster {
    seen: &IDLE_RAN_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_IDLE_RAN: PresentModule = present("bg_idle_ran", &[], &IDLE_RAN);

/// A cancel at rest of a work whose step began answers false, and the work goes to its end
/// `Finished`: an indivisible step that runs, held by a gate; a work that gives way whose first
/// step answered `Continue` and waits for its next (`core.md` amendment 100 point 1; fault
/// planted: the gate taken out, the cancel of `cancel_background`; both end `Cancelled`).
#[test]
fn an_idle_cancel_leaves_a_work_whose_step_ran() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_IDLE_RAN], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let opener = IDLE_RAN_SEEN.opener.take()?;
    // An indivisible step that runs.
    let (entered, open) = (Arc::new(AtomicBool::new(false)), gate());
    let opened = Lift::releasing(&open);
    let ticket = opener.spawn_background(
        Box::new(Held {
            entered: Arc::clone(&entered),
            gate: Arc::clone(&open),
            value: 6,
        }),
        indivisible(),
    )?;
    assert!(until(|| entered.load(Ordering::Acquire)));
    assert!(!opener.cancel_background_idle(ticket));
    drop(opened);
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        IDLE_RAN_SEEN.handed() > 0
    }));
    assert_eq!(IDLE_RAN_SEEN.finished.load(Ordering::Acquire), 1);
    // A work that gives way, one step past.
    let (steps, open) = (Arc::new(AtomicU32::new(0)), gate());
    let opened = Lift::releasing(&open);
    let ticket = opener.spawn_background(
        Box::new(Counted {
            steps: Arc::clone(&steps),
            gate: Arc::clone(&open),
        }),
        giving_way(JobPriority::Normal),
    )?;
    assert!(until(|| steps.load(Ordering::Acquire) > 0));
    assert!(!opener.cancel_background_idle(ticket));
    drop(opened);
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        IDLE_RAN_SEEN.handed() > 1
    }));
    assert_eq!(IDLE_RAN_SEEN.finished.load(Ordering::Acquire), 2);
    assert_eq!(IDLE_RAN_SEEN.cancelled.load(Ordering::Acquire), 0);
    drop((opener, commands));
    assert!(end_of_test(host, &mut ctx, scheduler, &[&IDLE_RAN_SEEN]));
    Ok(())
}

static IDLE_OTHER_LIFE_SEEN: Seen = Seen::new();
static IDLE_OTHER_LIFE: Poster = Poster {
    seen: &IDLE_OTHER_LIFE_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_IDLE_OTHER_LIFE: PresentModule = present("bg_idle_other_life", &[], &IDLE_OTHER_LIFE);

/// A cancel at rest by the opener of a life that ended, of a ticket of the case and number of
/// post the living life holds, answers false: the work of the living life is not touched and
/// ends `Finished` (`core.md` amendment 100 point 5; fault planted: the comparison of the life
/// taken out of the cancel at rest; the gate of the living work closed, it ends `Cancelled`).
#[test]
fn an_idle_cancel_of_another_life_is_false() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_IDLE_OTHER_LIFE], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let former = IDLE_OTHER_LIFE_SEEN.opener.take()?;
    ask(&host, "bg_idle_other_life", false, 81)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "bg_idle_other_life",
        ModuleState::Off
    ));
    ask(&host, "bg_idle_other_life", true, 82)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "bg_idle_other_life",
        ModuleState::On
    ));
    let places = HeldPlaces::default();
    let let_go = Lift::releasing(places.let_go());
    places.hold(&scheduler, 1)?;
    assert!(until(|| places.started() == 1));
    let opener = IDLE_OTHER_LIFE_SEEN.opener.take()?;
    let ticket = opener.spawn_background(Box::new(Sum::of(12)), indivisible())?;
    // A ticket the former life kept, of the same case and number of post.
    let kept = t3dd_module::test_support::ticket(ticket.case(), ticket.sequence());
    assert!(!former.cancel_background_idle(kept));
    drop(let_go);
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        IDLE_OTHER_LIFE_SEEN.handed() > 0
    }));
    assert_eq!(IDLE_OTHER_LIFE_SEEN.finished.load(Ordering::Acquire), 1);
    assert_eq!(IDLE_OTHER_LIFE_SEEN.value.load(Ordering::Acquire), 24);
    drop((former, opener, commands));
    assert!(end_of_test(
        host,
        &mut ctx,
        scheduler,
        &[&IDLE_OTHER_LIFE_SEEN]
    ));
    Ok(())
}

static TICKET_READ_SEEN: Seen = Seen::new();
static TICKET_READ: Poster = Poster {
    seen: &TICKET_READ_SEEN,
    at_prepare: AtPrepare::Nothing,
};
static P_TICKET_READ: PresentModule = present("bg_ticket_read", &[], &TICKET_READ);

/// A ticket reads the case and the number of post its line of `module.background.list` shows
/// (`core.md` amendment 100 point 2; fault planted: the two reads crossed, `case` giving the
/// number of post).
#[test]
fn a_ticket_reads_the_case_and_sequence_of_the_list() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_TICKET_READ], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext::main(&mut world);
    assert!(rest(&mut host, &mut ctx));
    let places = HeldPlaces::default();
    let let_go = Lift::releasing(places.let_go());
    places.hold(&scheduler, 1)?;
    assert!(until(|| places.started() == 1));
    let opener = TICKET_READ_SEEN.opener.take()?;
    let tickets = [
        opener.spawn_background(Box::new(Sum::of(1)), indivisible())?,
        opener.spawn_background(Box::new(Sum::of(2)), indivisible())?,
    ];
    assert_ne!(tickets[0].case(), tickets[1].case());
    assert_ne!(tickets[0].sequence(), tickets[1].sequence());
    let list: BackgroundList = result(&commands, "module.background.list", "{}")?;
    assert_eq!(list.works.len(), 2, "{list:?}");
    for ticket in tickets {
        assert!(
            list.works
                .iter()
                .any(|work| (work.case, work.sequence) == (ticket.case(), ticket.sequence())),
            "{ticket:?} in {list:?}"
        );
    }
    drop(let_go);
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        TICKET_READ_SEEN.handed() == 2
    }));
    drop((opener, commands));
    assert!(end_of_test(host, &mut ctx, scheduler, &[&TICKET_READ_SEEN]));
    Ok(())
}
