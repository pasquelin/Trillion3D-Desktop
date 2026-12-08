//! What the tests of the crates that run work on a scheduler share, and nothing the crate ships
//! (docs/regles/07-conventions-rust.md, the section on the test aids shared between crates;
//! docs/design/core.md amendment 39 point 1, ordonnanceur.md amendment 41 point 4): the
//! scheduler of the tests, the port of end that keeps what comes back, the exclusive node of a
//! closure, a graph compiled, bound and installed, and the threads without the timekeeper, each
//! written once.

use core::num::NonZeroUsize;

use t3dd_base::ModuleName;
use t3dd_collections::BoundedQueue;
use t3dd_topology::CpuTopology;

use crate::{
    BoundGraph, CompletionPort, Count, ExclusiveOutcome, ExclusiveTask, GraphSlot, GraphSpec,
    NativeThreads, NodeKind, NodeSpec, RunInput, RunOutcome, RunReport, Scheduler, SchedulerConfig,
    TIMEKEEPER_THREAD, TaskContext, TaskError, TaskFault, ThreadProvider,
};

/// Fixed (structure): the stack of each worker of the scheduler of the tests, small so that many
/// fit.
const STACK_BYTES: usize = 256 << 10;
/// Fixed (structure): the first arena of a task of the scheduler of the tests.
const ARENA_BYTES: usize = 64 << 10;

/// The scheduler of a host of the tests, on the machine `topology` the test gives
/// (`CpuTopology::given_one_level`, for one): two workers of frame and one of service, small
/// stacks.
pub fn test_scheduler(topology: &CpuTopology) -> Result<Scheduler, String> {
    Scheduler::start_with(&test_config(), topology, Box::new(NativeThreads))
        .map_err(|error| format!("the scheduler of the tests: {error}"))
}

/// The configuration of the scheduler of the tests: two workers of frame and one of service, at
/// most four participants, small stacks and arenas; a test that needs another changes its fields
/// (`SchedulerConfig { service_workers: Count::Set(2), ..test_config() }`).
pub fn test_config() -> SchedulerConfig {
    SchedulerConfig {
        frame_workers: Count::Set(2),
        service_workers: Count::Set(1),
        max_participants: Count::Set(4),
        stack_bytes_frame: STACK_BYTES,
        stack_bytes_service: STACK_BYTES,
        arena_initial_bytes: Some(ARENA_BYTES),
        ..SchedulerConfig::default()
    }
}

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

/// What an exclusive node of a closure runs.
type WholeRun = dyn Fn(&TaskContext<'_>, &mut dyn RunInput) -> Result<ExclusiveOutcome, TaskFault>
    + Send
    + Sync;

/// An exclusive node of a closure.
struct WholeNode(Box<WholeRun>);

impl ExclusiveTask for WholeNode {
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
    Box::new(WholeNode(Box::new(run)))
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

/// `spec` compiled on `scheduler` and bound without an input; a failure of the test, said, when
/// either refuses.
pub fn bound(scheduler: &Scheduler, spec: GraphSpec) -> BoundGraph {
    let compiled = scheduler
        .compile_graph(spec)
        .unwrap_or_else(|error| panic!("the graph of the test compiles: {error}"));
    compiled.bind(&mut ()).unwrap_or_else(|refused| {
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

/// `spec` [`bound`], then installed in `slot`; a failure of the test, said, when it is refused.
pub fn installed(scheduler: &Scheduler, slot: GraphSlot, spec: GraphSpec) {
    if let Err(refused) = scheduler.install_graph(slot, bound(scheduler, spec)) {
        panic!("the graph of the test is installed: {}", refused.error);
    }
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
