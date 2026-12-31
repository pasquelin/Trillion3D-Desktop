//! The aids of the tests of the scheduler under the two barriers of the rule
//! (docs/regles/07-conventions-rust.md): declared by `test_support` under
//! `cfg(any(test, all(feature = "test-support", debug_assertions)))`, and re-exported by it.

use core::any::Any;
use core::num::NonZeroUsize;
use core::ops::Range;
use core::sync::atomic::Ordering;

use t3dd_base::{ModuleName, NanoDuration};
use t3dd_collections::BoundedQueue;
use t3dd_command::JobPriority;
use t3dd_topology::CpuTopology;

use crate::participant::{WAITED_ROLE, WORKER_THREAD_PREFIX};
use crate::{
    AttachedThread, Band, BindError, BoundGraph, CompiledGraph, CompletionPort, Count,
    ExclusiveOutcome, ExclusiveTask, Family, FrameTask, GraphSlot, GraphSpec, JobHandle,
    NativeThreads, NodeKind, NodeSpec, PlanInput, PortId, RunInput, RunOutcome, RunReport,
    Scheduler, SchedulerConfig, SteppedJob, TIMEKEEPER_THREAD, TaskContext, TaskError, TaskFault,
    TaskKind, TaskPayload, TaskTraits, ThreadProvider, VersionBase, WorkPlan,
};

/// Fixed (structure): the workers of frame of the scheduler of a host of the tests.
const HOST_FRAME_WORKERS: u32 = 2;
/// Fixed (structure): the workers of service of the scheduler of a host of the tests.
const HOST_SERVICE_WORKERS: u32 = 1;

/// The scheduler of a host of the tests, on the machine `topology` the test gives
/// (`CpuTopology::given_one_level`, for one): [`test_config`], on the threads of the system.
pub fn test_scheduler(topology: &CpuTopology) -> Result<Scheduler, String> {
    Scheduler::start_with(&test_config(), topology, Box::new(NativeThreads))
        .map_err(|error| format!("the scheduler of the tests: {error}"))
}

/// The configuration of the scheduler of a host of the tests: [`SchedulerConfig::for_tests`]
/// with two workers of frame and one of service; a test that needs another changes its fields
/// (`SchedulerConfig { service_workers: Count::Set(2), ..test_config() }`).
pub fn test_config() -> SchedulerConfig {
    SchedulerConfig::for_tests(HOST_FRAME_WORKERS, HOST_SERVICE_WORKERS)
}

/// The configuration of a test that grows its families in play: [`SchedulerConfig::for_tests`]
/// with the places of `most` workers of frame and of service — the places of participant never
/// grow once the scheduler started — and `start` of each at the start.
pub fn growing(start: (u32, u32), most: (u32, u32)) -> SchedulerConfig {
    SchedulerConfig {
        frame_workers: Count::Set(start.0),
        service_workers: Count::Set(start.1),
        ..SchedulerConfig::for_tests(most.0, most.1)
    }
}

/// The scheduler of `config` on the machine `topology`, its threads given by `threads`, whose
/// workers of service, waited ones aside, and helpers of preparation are held once they made what
/// they keep, before they pose their class, while `hold` is set — at most the bound of the waits of the tests: they
/// search nothing meanwhile, as a worker a loaded machine keeps off the cores from its birth
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`). The start waits for them as for any worker of service.
///
/// # Errors
///
/// What `Scheduler::start_with` refuses.
pub fn start_with_service_held_before_its_class(
    config: &SchedulerConfig,
    topology: &CpuTopology,
    threads: Box<dyn ThreadProvider>,
    hold: &std::sync::Arc<core::sync::atomic::AtomicBool>,
) -> Result<Scheduler, TaskError> {
    use crate::participant::SERVICE_HELD_BEFORE_CLASS_AT_BIRTH;
    SERVICE_HELD_BEFORE_CLASS_AT_BIRTH.set(Some(std::sync::Arc::clone(hold)));
    let started = Scheduler::start_with(config, topology, threads);
    SERVICE_HELD_BEFORE_CLASS_AT_BIRTH.set(None);
    started
}

/// A scheduler without workers, on [`SchedulerConfig::for_tests`]`(0, 0)`, on the machine
/// `topology`: the thread of the test does the work. `threads` gives its dedicated threads
/// (`NoThreads` when none is born, `NativeThreads` when the producers of the test start some).
pub fn start_without_workers(
    topology: &CpuTopology,
    threads: Box<dyn ThreadProvider>,
) -> Result<Scheduler, TaskError> {
    Scheduler::start_with(&SchedulerConfig::for_tests(0, 0), topology, threads)
}

/// A scheduler of `config` without any thread of its own, on the machine `topology`: the thread
/// of the test does the work. Panics when it does not start. The tests of the crate only: the
/// one writing of that start in the crate, [`start_without_workers`] kept for the threads a test
/// gives and for the other crates.
#[cfg(test)]
pub(crate) fn threadless_on(config: &SchedulerConfig, topology: &CpuTopology) -> Scheduler {
    match Scheduler::start_with(config, topology, Box::new(crate::threads::NoThreads)) {
        Ok(scheduler) => scheduler,
        Err(error) => panic!("no scheduler: {error}"),
    }
}

/// [`threadless_on`] on one core of one level. The tests of the crate only.
#[cfg(test)]
pub(crate) fn threadless_on_one_core(config: &SchedulerConfig) -> Scheduler {
    threadless_on(config, &t3dd_topology::test_support::one_level_machine(1))
}

/// Starts `job`, a job in steps, as the job of a command of `priority`: in a place of the jobs
/// of the commands, its steps blocking as those of a store that answers at once. What the steps
/// of a command declared `interactive` do to the scheduler (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`),
/// without a registry, so that a test of the waited workers counts the allocations of the
/// scheduler alone. Its handle reads by `Scheduler::job_spawner`.
///
/// # Errors
///
/// `task.job_table_full`, `task.stopping`.
pub fn spawn_command_steps(
    scheduler: &Scheduler,
    job: Box<dyn SteppedJob>,
    priority: JobPriority,
) -> Result<JobHandle, TaskError> {
    crate::job::spawn_in_command_place(&scheduler.shared, job, priority)
}

/// Whether each thread `scheduler` made to run work — its workers, its helpers of preparation —
/// made what it keeps: its ring of the journal and its arena, at its birth, before it takes its
/// class. The start waits for the workers of frame, and for those of service a bounded time only;
/// the opening of a window of preparation waits for no helper. A test that counts what the process
/// allocates waits for all of them first.
pub fn every_thread_provisioned(scheduler: &Scheduler) -> bool {
    scheduler.shared.slots.iter().all(|slot| {
        !slot.occupant().lives_as_worker() || slot.state.provisioned.load(Ordering::Acquire) != 0
    })
}

/// Whether each helper of preparation of `scheduler` sleeps, its birth and its first turns behind
/// it; true with none. It allocates nothing: a window that counts the allocations may read it.
pub fn every_helper_asleep(scheduler: &Scheduler) -> bool {
    scheduler.shared.preparation.sets.iter().all(|set| {
        let asleep = set
            .asleep
            .iter()
            .filter(|asleep| asleep.load(Ordering::SeqCst))
            .count();
        asleep >= usize::try_from(set.alive()).unwrap_or(usize::MAX)
    })
}

/// An exclusive node that finishes at once, doing nothing.
pub struct FinishingNode;

impl ExclusiveTask for FinishingNode {
    fn run(
        &self,
        _: &TaskContext<'_>,
        _: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        Ok(ExclusiveOutcome::Finish)
    }
}

/// A parallel node of `blocks` blocks that does nothing; its drop runs `on_drop`, if given, for a
/// test that counts the bodies of its graphs let go.
pub struct IdleBlocks {
    /// Its blocks.
    blocks: u32,
    /// What its drop does, if anything.
    on_drop: Option<fn()>,
}

impl IdleBlocks {
    /// A node of `blocks` blocks whose drop does nothing.
    pub const fn new(blocks: u32) -> Self {
        Self {
            blocks,
            on_drop: None,
        }
    }

    /// A node of `blocks` blocks whose drop runs `on_drop`.
    pub const fn counted(blocks: u32, on_drop: fn()) -> Self {
        Self {
            blocks,
            on_drop: Some(on_drop),
        }
    }
}

impl FrameTask for IdleBlocks {
    fn plan(&self, _: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: self.blocks,
            rows: None,
        }
    }

    fn run(&self, _: &TaskContext<'_>, _: Range<u32>) -> Result<(), TaskFault> {
        Ok(())
    }
}

impl Drop for IdleBlocks {
    fn drop(&mut self) {
        if let Some(on_drop) = self.on_drop {
            on_drop();
        }
    }
}

/// A parallel node of one block whose run always panics, with `a system fails`.
pub struct AlwaysPanics;

impl FrameTask for AlwaysPanics {
    fn plan(&self, _: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 1,
            rows: None,
        }
    }

    fn run(&self, _: &TaskContext<'_>, _: Range<u32>) -> Result<(), TaskFault> {
        panic!("a system fails");
    }
}

/// A parallel node whose binding panics, with `a binding fails`.
pub struct BindPanics;

impl FrameTask for BindPanics {
    fn plan(&self, _: &PlanInput) -> WorkPlan {
        WorkPlan::default()
    }

    fn run(&self, _: &TaskContext<'_>, _: Range<u32>) -> Result<(), TaskFault> {
        Ok(())
    }

    fn bind(&mut self, _: &mut dyn Any) -> Result<(), BindError> {
        panic!("a binding fails");
    }
}

/// The body of [`DOES_NOTHING`].
fn do_nothing(_: &TaskContext<'_>, _: TaskPayload) {}

/// A task of fixed load that does nothing: what a test posts to fill a queue, wake a worker or
/// arm a timer whose run it does not read.
pub static DOES_NOTHING: TaskKind = TaskKind {
    name: "test.nothing",
    run: do_nothing,
};

/// What a run gave back to the port of a test.
pub struct Back {
    /// Its input, given back.
    pub input: Box<dyn RunInput>,
    /// Its report.
    pub report: RunReport,
    /// How it ended.
    pub outcome: RunOutcome,
}

/// A port of end of the tests that keeps what comes back, in a queue of fixed size.
pub struct KeptRuns(BoundedQueue<Back>);

impl KeptRuns {
    /// A port that keeps at most `room` runs not yet taken.
    pub fn new(room: NonZeroUsize) -> Self {
        Self(BoundedQueue::new(room))
    }

    /// The oldest run kept, taken.
    pub fn take(&self) -> Option<Back> {
        self.0.pop()
    }
}

impl CompletionPort for KeptRuns {
    fn finish(&self, input: Box<dyn RunInput>, report: &RunReport, outcome: RunOutcome) {
        // A full queue drops the run: a test keeps no more than its room.
        let _ = self.0.push(Back {
            input,
            report: *report,
            outcome,
        });
    }
}

/// Fixed (test): the pause between two looks of a wait of the tests of the scheduler, those of
/// the crate (`until`, the hold of a worker) and those of its test programs (`tests/poll`): the
/// test leaves the cores to what it waits for. Written once (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`). The
/// value of `t3dd_base::test_support::TEST_PAUSE`, the pause of the tests of every crate, written
/// here: under the option `test-support` alone, which the hold of a worker serves, the aids of
/// `t3dd_base` are not there (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
pub const TEST_POLL: core::time::Duration = core::time::Duration::from_millis(1);

// The two pauses stay one value: checked where the aids of `t3dd_base` are there.
#[cfg(test)]
const _: () = assert!(TEST_POLL.as_nanos() == t3dd_base::test_support::TEST_PAUSE.as_nanos());

/// Fixed (test): the budget of one pump of the thread of a test that waits ([`pumped_until`]):
/// past it, the thread looks again at what it waits for.
const WAIT_PUMP: NanoDuration = NanoDuration(1_000_000);

/// Fixed (test): the pause of the thread of a test that waits ([`pumped_until`]) when its pump
/// found nothing to run: the cores are left to the workers it waits for.
const IDLE_PAUSE: core::time::Duration = core::time::Duration::from_micros(50);

/// The thread of a test `me` takes part in the work of its scheduler — pumps of a fixed budget,
/// a short sleep when one found nothing to run — until `done` says so, at most `limit`: whether
/// it came, `done` read a last time past the bound. The one wait of the thread of a test on the
/// work of a scheduler (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): never a sleep without a bound, so a lot
/// that hangs fails the test instead of holding it. `done` is given the thread, to read what
/// it holds (`AttachedThread::is_done`). Allocates nothing.
///
/// # Errors
///
/// Those of `AttachedThread::pump`.
pub fn pumped_until(
    me: &mut AttachedThread,
    limit: core::time::Duration,
    done: &mut dyn FnMut(&AttachedThread) -> bool,
) -> Result<bool, TaskError> {
    let started = std::time::Instant::now();
    while !done(me) {
        if started.elapsed() > limit {
            return Ok(done(me));
        }
        if me.pump(WAIT_PUMP)?.idle {
            std::thread::sleep(IDLE_PAUSE);
        }
    }
    Ok(true)
}

/// Plays one lot of `slot` in `band` from `base` with `input`, posted by the attached thread
/// `me`, which takes part in it ([`pumped_until`]) until it ends, then takes its return from
/// `keep`, the port `port`, which the worker that ended the run calls right after: the return,
/// or, refused or past `limit`, what went wrong. The one play of a lot from the thread of a test
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`). Its waits are written here: an option of the tests turns on
/// no other (`t3dd_base::test_support::until_within` is out of its reach).
pub fn played_lot(
    me: &mut AttachedThread,
    (port, keep): (PortId, &KeptRuns),
    (slot, band, base): (GraphSlot, Band, VersionBase),
    input: Box<dyn RunInput>,
    limit: core::time::Duration,
) -> Result<Back, String> {
    let ticket = me
        .run_graph_owned(slot, band, base, input, port)
        .map_err(|refused| format!("the lot was refused: {}", refused.error))?;
    let pumped = |came: Result<bool, TaskError>, what: &str| match came {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("{what} within {limit:?}")),
        Err(error) => Err(format!(
            "the pump of the thread of the test failed: {error}"
        )),
    };
    pumped(
        pumped_until(me, limit, &mut |me| me.is_done(ticket).is_some()),
        "the lot never ended",
    )?;
    // The port is called right after the ticket ends, on the worker that ended the run.
    let mut back = None;
    pumped(
        pumped_until(me, limit, &mut |_| {
            back = back.take().or_else(|| keep.take());
            back.is_some()
        }),
        "the port never received the lot",
    )?;
    back.ok_or_else(|| String::from("the port never received the lot"))
}

/// What an exclusive node of a closure runs.
type WholeRun = dyn Fn(&TaskContext<'_>, &mut dyn RunInput) -> Result<ExclusiveOutcome, TaskFault>
    + Send
    + Sync;

/// The exclusive task of a closure: it runs its closure and gives back what the closure gives back.
/// [`exclusive_task`] and [`exclusive_node`] make one; a test that builds its task itself writes
/// `ExclusiveClosure(Box::new(|ctx, input| …))`.
pub struct ExclusiveClosure(pub Box<WholeRun>);

impl ExclusiveTask for ExclusiveClosure {
    fn run(
        &self,
        ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        (self.0)(ctx, input)
    }
}

/// The exclusive task that runs `run`, for a node a test makes itself.
pub fn exclusive_task(
    run: impl Fn(&TaskContext<'_>, &mut dyn RunInput) -> Result<ExclusiveOutcome, TaskFault>
    + Send
    + Sync
    + 'static,
) -> Box<dyn ExclusiveTask> {
    Box::new(ExclusiveClosure(Box::new(run)))
}

/// The exclusive node `name` of the module `module`, which runs `run`.
pub fn exclusive_node(
    name: &'static str,
    module: ModuleName,
    run: impl Fn(&TaskContext<'_>, &mut dyn RunInput) -> Result<ExclusiveOutcome, TaskFault>
    + Send
    + Sync
    + 'static,
) -> NodeSpec {
    NodeSpec::new(name, module, NodeKind::Exclusive(exclusive_task(run)))
}

/// The traits of a task of the background of the frame family, no blocking work.
pub fn frame_family() -> TaskTraits {
    TaskTraits {
        blocking: false,
        family: Some(Family::Frame),
        ..TaskTraits::default()
    }
}

/// `spec` compiled on `scheduler`; a failure of the test, said, when it is refused.
pub fn compiled(scheduler: &Scheduler, spec: GraphSpec) -> CompiledGraph {
    scheduler
        .compile_graph(spec)
        .unwrap_or_else(|error| panic!("the graph of the test compiles: {error}"))
}

/// `spec` [`compiled`] and bound without an input; a failure of the test, said, when either
/// refuses.
pub fn bound(scheduler: &Scheduler, spec: GraphSpec) -> BoundGraph {
    compiled(scheduler, spec)
        .bind(&mut ())
        .unwrap_or_else(|refused| {
            panic!(
                "the graph of the test binds: {} ({})",
                refused.node, refused.error.code
            )
        })
}

/// The graph `name` of one exclusive node of the same name, of `module`, which runs `task`;
/// [`bound`].
pub fn one_node_graph(
    scheduler: &Scheduler,
    name: &'static str,
    module: ModuleName,
    task: Box<dyn ExclusiveTask>,
) -> BoundGraph {
    let node = NodeSpec::new(name, module, NodeKind::Exclusive(task));
    bound(scheduler, GraphSpec::new(name, vec![node]))
}

/// Poses the cost of a wake `scheduler` weighs its graphs with, in place of the one it calibrated
/// at its start, which follows the machine and its load.
pub fn pose_wake_cost(scheduler: &Scheduler, cost: NanoDuration) {
    scheduler.shared.sleep.pose_wake_cost(cost);
}

/// A slot of graph of `scheduler`; a failure of the test, said, when none is left.
#[track_caller]
pub fn reserved_slot(scheduler: &Scheduler) -> GraphSlot {
    // Not through a closure: the failure points at the line of the test.
    match scheduler.reserve_graph_slot() {
        Ok(slot) => slot,
        Err(error) => panic!("a slot of graph is reserved: {error}"),
    }
}

/// A graph of one node that finishes.
pub fn finishes() -> GraphSpec {
    GraphSpec::new(
        "test",
        vec![NodeSpec::new(
            "finishes",
            t3dd_base::test_support::TEST_MODULE,
            NodeKind::Exclusive(Box::new(FinishingNode)),
        )],
    )
}

/// `spec` [`bound`], then installed in `slot`; a failure of the test, said, when it is refused.
#[track_caller]
pub fn installed(scheduler: &Scheduler, slot: GraphSlot, spec: GraphSpec) {
    install_bound(scheduler, slot, bound(scheduler, spec));
}

/// `graph`, already bound, installed in `slot`; a failure of the test, said, when it is refused.
#[track_caller]
pub fn install_bound(scheduler: &Scheduler, slot: GraphSlot, graph: BoundGraph) {
    if let Err(refused) = scheduler.install_graph(slot, graph) {
        panic!("the graph of the test is installed: {}", refused.error);
    }
}

/// The names of the nodes of `graph`, already bound, in their ranks, as `scheduler` reads them
/// once the graph is installed in a slot of its own, given back after; a failure of the test,
/// said, when the slot, the installation, the reading or the return is refused.
#[track_caller]
pub fn installed_names(scheduler: &Scheduler, graph: BoundGraph) -> Vec<&'static str> {
    let slot = reserved_slot(scheduler);
    install_bound(scheduler, slot, graph);
    // Not through a closure: the failure points at the line of the test.
    let names = match scheduler.graph_nodes(slot) {
        Ok(nodes) => nodes.iter().map(|node| node.name).collect(),
        Err(error) => panic!("the nodes of the graph read: {error}"),
    };
    if let Err(error) = scheduler.release_graph_slot(slot) {
        panic!("the slot of graph is given back: {error}");
    }
    names
}

/// The threads of the system, but never the thread of the timekeeper: the path where the provider
/// refuses it, every keeper of time sleeping until its deadline itself, or handing a deadline
/// over among themselves.
#[derive(Clone, Copy, Debug, Default)]
pub struct WithoutTimekeeper;

impl ThreadProvider for WithoutTimekeeper {
    fn spawn(
        &self,
        name: &str,
        stack_bytes: usize,
        body: Box<dyn FnOnce() + Send>,
    ) -> Result<(), TaskError> {
        if name == TIMEKEEPER_THREAD {
            return Err(TaskError::ThreadSpawnFailed {
                reason: "the tests refuse the thread of the timekeeper",
            });
        }
        NativeThreads.spawn(name, stack_bytes, body)
    }

    fn max_threads(&self) -> u32 {
        NativeThreads.max_threads()
    }

    fn caller_may_block(&self) -> bool {
        NativeThreads.caller_may_block()
    }
}

/// The role of a worker of the scheduler, as the name of its thread says it
/// (`t3dd-<role>-<place>`, as the scheduler names its workers).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WorkerRole {
    /// A worker of the frame family.
    Frame,
    /// A worker of the service family, not a waited one.
    Service,
    /// A waited worker: of the service family, at `task.waited_class`.
    Waited,
}

impl WorkerRole {
    /// Every role.
    pub const ALL: [Self; 3] = [Self::Frame, Self::Service, Self::Waited];

    /// The role as the name of the thread writes it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Frame => Family::Frame.name(),
            Self::Service => Family::Service.name(),
            Self::Waited => WAITED_ROLE,
        }
    }

    /// Whether the role is one of the service family: a worker of service or a waited worker.
    pub const fn of_service_family(self) -> bool {
        matches!(self, Self::Service | Self::Waited)
    }
}

/// The role of the worker whose thread is named `name`; `None` for any other thread.
pub fn worker_role_of(name: &str) -> Option<WorkerRole> {
    let (role, _) = name.strip_prefix(WORKER_THREAD_PREFIX)?.rsplit_once('-')?;
    WorkerRole::ALL
        .into_iter()
        .find(|known| known.name() == role)
}

/// The role of the worker that runs the calling thread; `None` off the workers.
pub fn current_worker_role() -> Option<WorkerRole> {
    std::thread::current().name().and_then(worker_role_of)
}
