//! What the tests of the crates that run work on a scheduler share, and nothing the crate ships
//! (docs/regles/07-conventions-rust.md, the section on the test aids shared between crates;
//! docs/design/ordonnanceur.md amendment 40 points 1 and 2, amendment 41 point 4; core.md
//! amendment 39 point 1): the configuration and the scheduler of the tests, the scheduler without
//! workers, the port of end that keeps what comes back, the exclusive node of a closure and the
//! one that finishes, a graph compiled, bound and installed, and the threads without the
//! timekeeper, each written once.
//!
//! Exception (1) of the rule, named by ordonnanceur.md amendment 40 point 1: the module is
//! declared under `cfg(any(test, feature = "test-support"))` alone, and
//! [`SchedulerConfig::for_tests`] with the constants it reads has only that condition, because
//! the tests of `t3dd_gpu_metal` build their configuration by it under the profile
//! `bridge-alloc`, which turns the debug assertions off to count the allocations. Every other
//! item carries the two barriers of the rule.

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
use core::num::NonZeroUsize;

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
use t3dd_base::ModuleName;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
use t3dd_collections::BoundedQueue;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
use t3dd_topology::CpuTopology;

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
use crate::{
    BoundGraph, CompletionPort, ExclusiveOutcome, ExclusiveTask, GraphSlot, GraphSpec,
    NativeThreads, NodeKind, NodeSpec, RunInput, RunOutcome, RunReport, Scheduler,
    TIMEKEEPER_THREAD, TaskContext, TaskError, TaskFault, TaskKind, TaskPayload, ThreadProvider,
};
use crate::{Count, SchedulerConfig, TaskSettings};

// Exception (1) of the rule: under the barrier of the module alone, for the profile
// `bridge-alloc`, as `SchedulerConfig::for_tests`, which reads it.
/// Fixed (structure): the stack of each worker of a scheduler of the tests, small so that many
/// fit.
const TEST_STACK_BYTES: usize = 256 << 10;
// Exception (1) of the rule: under the barrier of the module alone, for the profile
// `bridge-alloc`, as `SchedulerConfig::for_tests`, which reads it.
/// Fixed (structure): the first arena of a task of a scheduler of the tests.
const TEST_ARENA_BYTES: usize = 64 << 10;

/// Fixed (structure): the workers of frame of the scheduler of a host of the tests.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
const HOST_FRAME_WORKERS: u32 = 2;
/// Fixed (structure): the workers of service of the scheduler of a host of the tests.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
const HOST_SERVICE_WORKERS: u32 = 1;

// Exception (1) of the rule (ordonnanceur.md amendment 40 point 1): under the barrier of the
// module alone, for the profile `bridge-alloc`, without debug assertions, under which the tests
// of `t3dd_gpu_metal` build their scheduler by it.
impl SchedulerConfig {
    /// The configuration of a scheduler of the tests: the speed probe off, `frame` workers of
    /// frame and `service` of service, as many places as they and one more thread take (never
    /// fewer than the lowest bound of `task.max_participants`), small stacks and arenas. A test
    /// that needs another field changes it on the value given back.
    pub fn for_tests(frame: u32, service: u32) -> SchedulerConfig {
        let mut config = SchedulerConfig {
            frame_workers: Count::Set(frame),
            service_workers: Count::Set(service),
            max_participants: Count::Set(
                frame
                    .saturating_add(service)
                    .saturating_add(1)
                    .max(*TaskSettings::MAX_PARTICIPANTS_RANGE.start()),
            ),
            stack_bytes_frame: TEST_STACK_BYTES,
            stack_bytes_service: TEST_STACK_BYTES,
            arena_initial_bytes: Some(TEST_ARENA_BYTES),
            ..SchedulerConfig::default()
        };
        config.throttle.probe = false;
        config
    }
}

/// The scheduler of a host of the tests, on the machine `topology` the test gives
/// (`CpuTopology::given_one_level`, for one): [`test_config`], on the threads of the system.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub fn test_scheduler(topology: &CpuTopology) -> Result<Scheduler, String> {
    Scheduler::start_with(&test_config(), topology, Box::new(NativeThreads))
        .map_err(|error| format!("the scheduler of the tests: {error}"))
}

/// The configuration of the scheduler of a host of the tests: [`SchedulerConfig::for_tests`]
/// with two workers of frame and one of service; a test that needs another changes its fields
/// (`SchedulerConfig { service_workers: Count::Set(2), ..test_config() }`).
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub fn test_config() -> SchedulerConfig {
    SchedulerConfig::for_tests(HOST_FRAME_WORKERS, HOST_SERVICE_WORKERS)
}

/// A scheduler without workers, on [`SchedulerConfig::for_tests`]`(0, 0)`, on the machine
/// `topology`: the thread of the test does the work. `threads` gives its dedicated threads
/// (`NoThreads` when none is born, `NativeThreads` when the producers of the test start some).
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub fn start_without_workers(
    topology: &CpuTopology,
    threads: Box<dyn ThreadProvider>,
) -> Result<Scheduler, TaskError> {
    Scheduler::start_with(&SchedulerConfig::for_tests(0, 0), topology, threads)
}

/// An exclusive node that finishes at once, doing nothing.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub struct FinishingNode;

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
impl ExclusiveTask for FinishingNode {
    fn run(
        &self,
        _: &TaskContext<'_>,
        _: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        Ok(ExclusiveOutcome::Finish)
    }
}

/// The body of [`DOES_NOTHING`].
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
fn do_nothing(_: &TaskContext<'_>, _: TaskPayload) {}

/// A task of fixed load that does nothing: what a test posts to fill a queue, wake a worker or
/// arm a timer whose run it does not read.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub static DOES_NOTHING: TaskKind = TaskKind {
    name: "test.nothing",
    run: do_nothing,
};

/// What a run gave back to the port of a test.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub struct Back {
    /// Its input, given back.
    pub input: Box<dyn RunInput>,
    /// Its report.
    pub report: RunReport,
    /// How it ended.
    pub outcome: RunOutcome,
}

/// A port of end of the tests that keeps what comes back, in a queue of fixed size.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub struct KeptRuns(BoundedQueue<Back>);

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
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

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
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
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
type WholeRun = dyn Fn(&TaskContext<'_>, &mut dyn RunInput) -> Result<ExclusiveOutcome, TaskFault>
    + Send
    + Sync;

/// An exclusive node of a closure.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
struct WholeNode(Box<WholeRun>);

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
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
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub fn exclusive_task(
    run: impl Fn(&TaskContext<'_>, &mut dyn RunInput) -> Result<ExclusiveOutcome, TaskFault>
    + Send
    + Sync
    + 'static,
) -> Box<dyn ExclusiveTask> {
    Box::new(WholeNode(Box::new(run)))
}

/// The exclusive node `name` of the module `module`, which runs `run`.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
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
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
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
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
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
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub fn installed(scheduler: &Scheduler, slot: GraphSlot, spec: GraphSpec) {
    if let Err(refused) = scheduler.install_graph(slot, bound(scheduler, spec)) {
        panic!("the graph of the test is installed: {}", refused.error);
    }
}

/// The threads of the system, but never the thread of the timekeeper: the path where the provider
/// refuses it, every keeper of time sleeping until its deadline itself, or handing a deadline
/// over among themselves.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
#[derive(Clone, Copy, Debug, Default)]
pub struct WithoutTimekeeper;

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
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
