//! What the test programs of the switch of a system share (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md
//! amendment 50): a parallel system that counts what it plans and runs, the nodes of a graph, a
//! scheduler with the thread of the test attached as the conductor of its graphs, and the runs of
//! a graph.

use core::ops::Range;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_base::test_support::TEST_MODULE;
use t3dd_tasks::test_support::exclusive_node;
use t3dd_tasks::{
    AttachedThread, ExclusiveOutcome, FrameTask, GraphSlot, GraphSpec, NodeId, NodeKind,
    NodeOrigin, NodeReading, NodeSpec, PlanInput, Scheduler, SchedulerConfig, TaskContext,
    TaskFault, WorkPlan,
};
use t3dd_topology::test_support::{TEST_CORES, one_level_machine};

use crate::l5_graphs;

/// The blocks a parallel node plans when it plans something.
pub const BLOCKS: u32 = 8;

/// The steps of each run: its first, and those its final node plays again.
pub const STEPS: u32 = 5;

/// A parallel system: it plans `blocks` (0: nothing), counts the blocks it runs, and panics
/// while `panics` is set.
#[derive(Clone, Default)]
pub struct System {
    pub blocks: Arc<AtomicU32>,
    pub planned: Arc<AtomicU64>,
    pub ran: Arc<AtomicU64>,
    pub panics: Arc<AtomicBool>,
}

impl System {
    pub fn new() -> Self {
        let system = Self::default();
        system.blocks.store(BLOCKS, Ordering::Release);
        system
    }
}

impl FrameTask for System {
    fn plan(&self, _: &PlanInput) -> WorkPlan {
        let blocks = self.blocks.load(Ordering::Acquire);
        if blocks > 0 {
            self.planned.fetch_add(1, Ordering::AcqRel);
        }
        WorkPlan { blocks, rows: None }
    }

    fn run(&self, _: &TaskContext<'_>, blocks: Range<u32>) -> Result<(), TaskFault> {
        assert!(
            !self.panics.load(Ordering::Acquire),
            "a system of the test fails"
        );
        self.ran
            .fetch_add(u64::from(blocks.end - blocks.start), Ordering::AcqRel);
        Ok(())
    }
}

/// The node of `system`, named `name`.
pub fn system_node(name: &'static str, system: &System) -> NodeSpec {
    NodeSpec::new(
        name,
        TEST_MODULE,
        NodeKind::Parallel(Box::new(system.clone())),
    )
}

/// An exclusive system that always runs.
pub fn always(name: &'static str) -> NodeSpec {
    exclusive_node(name, TEST_MODULE, |_, _| Ok(ExclusiveOutcome::Continue))
}

/// The final node, of the template of the step: it plays the step again until the run has
/// played `STEPS`, then finishes. Exclusive and declared last, it follows every node.
fn final_node() -> NodeSpec {
    let played = AtomicU32::new(0);
    let mut node = exclusive_node("end", TEST_MODULE, move |_, _| {
        if played.fetch_add(1, Ordering::AcqRel) + 1 < STEPS {
            Ok(ExclusiveOutcome::RepeatStep)
        } else {
            played.store(0, Ordering::Release);
            Ok(ExclusiveOutcome::Finish)
        }
    });
    node.origin = NodeOrigin::Template;
    node
}

/// A scheduler of three workers of frame, `timed` or not, with the thread of the test attached
/// as the conductor of its graphs.
pub fn start(timed: bool) -> (Scheduler, AttachedThread) {
    let mut config = SchedulerConfig::for_tests(3, 1);
    config.graph.node_timing = timed;
    let scheduler = Scheduler::start(&config, &one_level_machine(TEST_CORES))
        .unwrap_or_else(|error| panic!("the scheduler did not start: {error}"));
    let me = l5_graphs::participant(&scheduler);
    (scheduler, me)
}

/// `nodes`, then the final node, installed in a new slot.
pub fn install(scheduler: &Scheduler, mut nodes: Vec<NodeSpec>) -> GraphSlot {
    let slot = l5_graphs::slot(scheduler);
    nodes.push(final_node());
    l5_graphs::install(scheduler, slot, GraphSpec::new("test", nodes));
    slot
}

/// `runs` runs of `slot`, each of `STEPS` steps, waited for one after the other.
pub fn play(me: &mut AttachedThread, slot: GraphSlot, runs: u32) {
    for _ in 0..runs {
        l5_graphs::run_once(me, slot);
    }
}

/// The reading of node `name` of the graph of `slot`.
pub fn reading(scheduler: &Scheduler, slot: GraphSlot, name: &str) -> NodeReading {
    scheduler
        .graph_nodes(slot)
        .unwrap_or_else(|error| panic!("the graph is read: {error}"))
        .into_iter()
        .find(|node| node.name == name)
        .unwrap_or_else(|| panic!("no node `{name}`"))
}

/// The rank of node `name` of the graph of `slot`.
pub fn rank(scheduler: &Scheduler, slot: GraphSlot, name: &str) -> NodeId {
    reading(scheduler, slot, name).rank
}
