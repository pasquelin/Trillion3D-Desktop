//! What the tests of lot L3 share: the bound of time, machines given rather than read, a
//! port of end that keeps what comes back, a harness that plays the conductor of a track from
//! an attached participant, nodes made of closures, and queues filled to the brim. Each test
//! program of the lot uses all of it.

use core::any::Any;
use core::num::NonZeroUsize;
use core::ops::Range;
use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Instant;

use t3dd_base::{ModuleName, NanoDuration};
use t3dd_collections::BoundedQueue;
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, CompletionPort, CoreOccupancy, ExclusiveOutcome,
    ExclusiveTask, FrameTask, GraphSlot, GraphSpec, NodeKind, NodeSpec, PlanInput, PortId,
    RunInput, RunOutcome, RunReport, RunWait, Scheduler, SchedulerConfig, TaskContext, TaskFault,
    TaskKind, TaskPayload, ThreadProvider, VersionBase, WorkPlan,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

/// The bound of time of a test.
pub const LIMIT: Duration = Duration::from_secs(120);

/// Runs `body` on a thread of its own, and fails if it does not end within `LIMIT`; failed
/// on that thread, it fails with the same message.
pub fn within<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        let _ = sender.send(body());
    });
    match receiver.recv_timeout(LIMIT) {
        Ok(value) => value,
        Err(mpsc::RecvTimeoutError::Disconnected) => match thread.join() {
            Err(payload) => std::panic::resume_unwind(payload),
            Ok(()) => panic!("the test ended without its result"),
        },
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("the test did not end within {LIMIT:?}"),
    }
}

/// A machine of `cores` cores of one level, given rather than read.
pub fn one_level(cores: u16) -> CpuTopology {
    let description = TopologyDescription::of_levels(
        vec![LevelDescription::cores("Performance", cores)],
        128,
        16_384,
    );
    match CpuTopology::from_description(&description) {
        Ok(topology) => topology,
        Err(error) => panic!("a test topology: {error}"),
    }
}

/// The settings of a test with `frame` workers of frame and one of service, the probe off,
/// small stacks so that hundreds of workers fit.
pub fn config(frame: u32) -> SchedulerConfig {
    let mut config = SchedulerConfig::default();
    config.throttle.probe = false;
    config.frame_workers = t3dd_tasks::Count::Set(frame);
    config.service_workers = t3dd_tasks::Count::Set(1);
    // The frame workers and two more. The first place past the frame workers holds the worker
    // of service, and is also the one more than them the range of `task.frame_workers` asks.
    // The second keeps two places at least, the range of `task.max_participants`, with no
    // frame worker; with frame workers, it stays free.
    config.max_participants = t3dd_tasks::Count::Set(frame + 2);
    config.stack_bytes_frame = 256 << 10;
    config.stack_bytes_service = 256 << 10;
    config.arena_initial_bytes = Some(64 << 10);
    config
}

/// What a run gave back.
pub struct Back {
    pub input: Box<dyn RunInput>,
    pub report: RunReport,
    pub outcome: RunOutcome,
}

/// A port of end that keeps what comes back, in a queue of fixed size.
pub struct Keep {
    back: BoundedQueue<Back>,
}

impl CompletionPort for Keep {
    fn finish(&self, input: Box<dyn RunInput>, report: &RunReport, outcome: RunOutcome) {
        let _ = self.back.push(Back {
            input,
            report: *report,
            outcome,
        });
    }
}

/// The conductor of a test: the scheduler, an attached participant, a registered port.
pub struct Harness {
    pub scheduler: Scheduler,
    pub me: AttachedThread,
    pub port: PortId,
    keep: Arc<Keep>,
}

impl Harness {
    /// A harness on `topology` with `config` and the threads of the system.
    pub fn new(config: &SchedulerConfig, topology: &CpuTopology) -> Self {
        Self::with(Scheduler::start(config, topology))
    }

    /// A harness whose threads come from `provider`.
    pub fn with_provider(
        config: &SchedulerConfig,
        topology: &CpuTopology,
        provider: Box<dyn ThreadProvider>,
    ) -> Self {
        Self::with(Scheduler::start_with(config, topology, provider))
    }

    fn with(started: Result<Scheduler, t3dd_tasks::TaskError>) -> Self {
        let scheduler = match started {
            Ok(scheduler) => scheduler,
            Err(error) => panic!("the scheduler did not start: {error}"),
        };
        let me = match scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
        {
            Ok(me) => me,
            Err(error) => panic!("the test thread was not attached: {error}"),
        };
        let keep = Arc::new(Keep {
            back: BoundedQueue::new(NonZeroUsize::MIN.saturating_add(3)),
        });
        let port = match scheduler.register_port(keep.clone()) {
            Ok(port) => port,
            Err(error) => panic!("no port: {error}"),
        };
        Self {
            scheduler,
            me,
            port,
            keep,
        }
    }

    /// Compiles, binds with no storage, and installs `spec` in a new slot.
    pub fn install(&self, spec: GraphSpec) -> GraphSlot {
        let slot = match self.scheduler.reserve_graph_slot() {
            Ok(slot) => slot,
            Err(error) => panic!("no slot: {error}"),
        };
        self.reinstall(slot, spec);
        slot
    }

    /// Compiles, binds and installs `spec` in `slot`, between two lots.
    pub fn reinstall(&self, slot: GraphSlot, spec: GraphSpec) {
        let compiled = match self.scheduler.compile_graph(spec) {
            Ok(compiled) => compiled,
            Err(error) => panic!("not compiled: {error}"),
        };
        let bound = match compiled.bind(&mut ()) {
            Ok(bound) => bound,
            Err(refused) => panic!("not bound: {}", refused.node),
        };
        if let Err(refused) = self.scheduler.install_graph(slot, bound) {
            panic!("not installed: {}", refused.error);
        }
    }

    /// Plays one lot of `slot` with `input`: posted, waited for cooperatively, and what the
    /// port received.
    pub fn lot(
        &mut self,
        slot: GraphSlot,
        band: Band,
        base: VersionBase,
        input: Box<dyn RunInput>,
    ) -> Back {
        let ticket = match self.me.run_graph_owned(slot, band, base, input, self.port) {
            Ok(ticket) => ticket,
            Err(refused) => panic!("the lot was refused: {}", refused.error),
        };
        let started = Instant::now();
        loop {
            match self.me.wait(ticket) {
                Ok(RunWait::Finished(_)) => break,
                Ok(RunWait::NotYet) => {}
                Err(error) => panic!("the wait failed: {error}"),
            }
            assert!(started.elapsed() < LIMIT, "the lot never ended");
        }
        // The port is called right after the ticket ends, on the worker that ended the run.
        loop {
            if let Some(back) = self.keep.back.pop() {
                return back;
            }
            assert!(self.me.pump(NanoDuration(10_000)).is_ok());
            assert!(started.elapsed() < LIMIT, "the port never received the lot");
            std::thread::yield_now();
        }
    }
}

/// The world of a test track: what its exclusive nodes read and write.
#[derive(Default)]
pub struct Track {
    /// The steps played, across lots.
    pub step: u64,
    /// The step a lot ends at (its final node gives `Finish` there).
    pub until: u64,
    /// The steps that ended a lot early (`EndRun` there).
    pub end_at: Option<u64>,
}

impl RunInput for Track {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn step_mark(&self) -> u64 {
        self.step
    }
}

/// The track inside an input.
pub fn track(input: &mut dyn RunInput) -> &mut Track {
    match input.as_any_mut().downcast_mut::<Track>() {
        Some(track) => track,
        None => panic!("the input of a test lot is a track"),
    }
}

/// The track an input given back holds.
pub fn back_track(back: &mut Back) -> &mut Track {
    track(back.input.as_mut())
}

/// What a parallel node of closures runs.
pub type RunBlocks = dyn Fn(&TaskContext<'_>, Range<u32>) + Send + Sync;

/// A parallel node of closures: its plan, its batches.
pub struct Par {
    pub plan: Box<dyn Fn(&PlanInput) -> WorkPlan + Send + Sync>,
    pub run: Box<RunBlocks>,
}

impl FrameTask for Par {
    fn plan(&self, input: &PlanInput) -> WorkPlan {
        (self.plan)(input)
    }

    fn run(&self, ctx: &TaskContext<'_>, blocks: Range<u32>) -> Result<(), TaskFault> {
        (self.run)(ctx, blocks);
        Ok(())
    }
}

/// What an exclusive node of a closure runs.
pub type RunWhole = dyn Fn(&TaskContext<'_>, &mut dyn RunInput) -> ExclusiveOutcome + Send + Sync;

/// An exclusive node of a closure.
pub struct Excl(pub Box<RunWhole>);

impl ExclusiveTask for Excl {
    fn run(
        &self,
        ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        Ok((self.0)(ctx, input))
    }
}

/// The module of the nodes of the tests.
pub const MODULE: ModuleName = ModuleName("test");

/// A parallel node of `blocks` blocks running `run`.
pub fn par(
    name: &'static str,
    blocks: u32,
    run: impl Fn(&TaskContext<'_>, Range<u32>) + Send + Sync + 'static,
) -> NodeSpec {
    NodeSpec::new(
        name,
        MODULE,
        NodeKind::Parallel(Box::new(Par {
            plan: Box::new(move |_| WorkPlan { blocks, rows: None }),
            run: Box::new(run),
        })),
    )
}

/// An exclusive node running `run`.
pub fn excl(
    name: &'static str,
    run: impl Fn(&TaskContext<'_>, &mut dyn RunInput) -> ExclusiveOutcome + Send + Sync + 'static,
) -> NodeSpec {
    NodeSpec::new(
        name,
        MODULE,
        NodeKind::Exclusive(Box::new(Excl(Box::new(run)))),
    )
}

/// The final node of a lot of steps: it counts the step, then arms the next one until the
/// track's `until`, and finishes there.
pub fn step_end(name: &'static str) -> NodeSpec {
    excl(name, |_, input| {
        let track = track(input);
        track.step += 1;
        if track.step < track.until {
            ExclusiveOutcome::RepeatStep
        } else {
            ExclusiveOutcome::Finish
        }
    })
}

/// The places of the counters of the fillers: one per test that fills the queues.
const FILL_PLACES: usize = 5;

/// The tasks that filled the queues of a test, by the first word of the payload: one place per
/// test that fills them.
pub static FILLED: [AtomicU64; FILL_PLACES] = [const { AtomicU64::new(0) }; FILL_PLACES];

/// The counter of `counters` at `at`, the first word of a payload of a filler: a place out of
/// the counters is a fault of the test, and panics.
pub fn counter_at(counters: &'static [AtomicU64; FILL_PLACES], at: u64) -> &'static AtomicU64 {
    let Some(count) = usize::try_from(at).ok().and_then(|at| counters.get(at)) else {
        panic!("a place of the fillers");
    };
    count
}

fn fill(_: &TaskContext<'_>, payload: TaskPayload) {
    counter_at(&FILLED, payload.0[0]).fetch_add(1, Ordering::AcqRel);
}

pub static FILL: TaskKind = TaskKind {
    name: "test.fill",
    run: fill,
};

/// The settings of a test whose queues are filled: each at the fewest places its setting
/// admits.
pub fn small_queues(frame: u32) -> SchedulerConfig {
    let mut config = config(frame);
    config.local_queue_slots = *t3dd_tasks::TaskSettings::LOCAL_QUEUE_SLOTS_RANGE.start();
    config.global_queue_slots =
        t3dd_tasks::Count::Set(*t3dd_tasks::TaskSettings::GLOBAL_QUEUE_SLOTS_RANGE.start());
    config
}

/// The posts `fill_own` saw refused, by the first word of the payload as `FILLED`: a panic
/// inside a task would be caught there, and seen only much later as a filler that never ran.
static FILL_REFUSED: [AtomicU64; FILL_PLACES] = [const { AtomicU64::new(0) }; FILL_PLACES];

/// Fills, from inside a task, the queue of its own thread with as many tasks counted at the
/// first word of the payload as the second word says.
fn fill_own(ctx: &TaskContext<'_>, payload: TaskPayload) {
    for _ in 0..payload.0[1] {
        if ctx
            .spawn_fixed(&FILL, TaskPayload([payload.0[0], 0, 0, 0]), Band::Frame)
            .is_err()
        {
            counter_at(&FILL_REFUSED, payload.0[0]).fetch_add(1, Ordering::AcqRel);
        }
    }
}

static FILL_OWN: TaskKind = TaskKind {
    name: "test.fill_own",
    run: fill_own,
};

/// Fills the queue of the test thread and the global shelf of the bands of a frame with tasks
/// counted at `at`; how many. What the thread posts outside a task goes on the global shelf
/// (amendment 25 point 16): the shelf is filled first, then a task that finds it full runs
/// here and fills the thread's own queue from inside.
pub fn fill_queues(harness: &mut Harness, at: u64) -> u64 {
    let local = harness.scheduler.local_queue_slots();
    let global = harness.scheduler.status().global_queue_slots;
    for _ in 0..global {
        assert!(
            harness
                .me
                .spawn_fixed(&FILL, TaskPayload([at, 0, 0, 0]), Band::Frame)
                .is_ok()
        );
    }
    let refused = counter_at(&FILL_REFUSED, at).load(Ordering::Acquire);
    assert!(
        harness
            .me
            .spawn_fixed(
                &FILL_OWN,
                TaskPayload([at, local as u64, 0, 0]),
                Band::Frame
            )
            .is_ok()
    );
    assert_eq!(
        counter_at(&FILL_REFUSED, at).load(Ordering::Acquire),
        refused,
        "no filler is refused"
    );
    (local + global) as u64
}

/// Runs every task that filled the queues, at `at`: they all ran within `LIMIT`.
pub fn drain_fillers(harness: &mut Harness, at: u64, count: u64) {
    let started = Instant::now();
    let filled = counter_at(&FILLED, at);
    while filled.load(Ordering::Acquire) < count {
        assert!(harness.me.pump(NanoDuration(1_000_000)).is_ok());
        assert!(
            started.elapsed() < LIMIT,
            "the tasks that filled the queues never ran"
        );
    }
}
