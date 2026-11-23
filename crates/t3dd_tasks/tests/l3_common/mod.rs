//! What the tests of lot L3 share: the bound of time, machines given rather than read, a
//! port of end that keeps what comes back, a harness that plays the conductor of a track from
//! an attached participant, and nodes made of closures. Each test program of the lot uses all
//! of it.

use core::any::Any;
use core::num::NonZeroUsize;
use core::ops::Range;
use core::time::Duration;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Instant;

use t3dd_base::{ModuleName, NanoDuration};
use t3dd_collections::BoundedQueue;
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, CompletionPort, CoreOccupancy, ExclusiveOutcome,
    ExclusiveTask, FrameTask, GraphSlot, GraphSpec, NodeKind, NodeSpec, PlanInput, PortId,
    RunInput, RunOutcome, RunReport, Scheduler, SchedulerConfig, TaskContext, TaskFault,
    ThreadProvider, VersionBase, WaitReport, WorkPlan,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

/// The bound of time of a test.
pub const LIMIT: Duration = Duration::from_secs(120);

/// Runs `body` on a thread of its own, and fails if it does not end within `LIMIT`.
pub fn within<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(body());
    });
    match receiver.recv_timeout(LIMIT) {
        Ok(value) => value,
        Err(_) => panic!("the test did not end within {LIMIT:?}"),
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

/// The settings of a test with `frame` workers of frame and none of service, the probe off,
/// small stacks so that hundreds of workers fit.
pub fn config(frame: u32) -> SchedulerConfig {
    let mut config = SchedulerConfig::default();
    config.throttle.probe = false;
    config.frame_workers = t3dd_tasks::Count::Set(frame);
    config.service_workers = t3dd_tasks::Count::Set(1);
    config.max_participants = t3dd_tasks::Count::Set(frame + 1);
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
                Ok(WaitReport::Done) => break,
                Ok(WaitReport::NotYet) => {}
                Err(error) => panic!("the wait failed: {error}"),
            }
            assert!(started.elapsed() < LIMIT, "the lot never ended");
        }
        // The port is called right after the ticket ends, on the worker that ended the run.
        loop {
            if let Some(back) = self.keep.back.pop() {
                return back;
            }
            self.me.pump(NanoDuration(10_000));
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
