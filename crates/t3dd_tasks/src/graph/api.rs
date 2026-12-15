//! What the scheduler offers for the graphs (§4): reserve a slot, compile, install, register
//! a port, signal a milestone, read the nodes of a graph, list and resume the systems
//! suspended after a panic, switch a system off and on; and the child of a node, counted in
//! it.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{ModuleName, MonotonicClock};

use super::GraphWork;
use super::body::{NOT_TIMED, NodeTask, accept_signal, mark_as_range, withdraw_signal};
use super::compile::{BoundGraph, CompiledGraph, compile};
use super::error::GraphError;
use super::run::{CompletionPort, MilestoneRef, NodeId, SuspendedSystem};
use super::spec::{AccessSet, Determinism, GpuVariantId, GraphSpec, NodeOrigin};
use super::table::{GraphSlot, PortId};
use crate::fixed::{PooledTask, TaskKind, TaskPayload};
use crate::participant::{
    NodeRank, Poster, Route, Scheduler, TaskContext, TaskError, post_ref, run_pooled,
};
use crate::queue::{Band, TaskRef};

/// An installation refused: the graph comes back, for another try at the next service.
pub struct InstallRefused {
    /// Why.
    pub error: GraphError,
    /// The graph.
    pub graph: BoundGraph,
}

/// What a node of a graph installed is, for `task.graph.get`.
#[derive(Clone, PartialEq, Debug)]
pub struct NodeReading {
    /// Its rank.
    pub rank: NodeId,
    /// Its name.
    pub name: &'static str,
    /// Its module.
    pub module: ModuleName,
    /// Its band.
    pub band: Band,
    /// Its kind: `parallel`, `exclusive` or `milestone`.
    pub kind: &'static str,
    /// Its origin.
    pub origin: NodeOrigin,
    /// The determinism it needs.
    pub determinism: Determinism,
    /// Its GPU version, declared and never chosen in P1.
    pub gpu_variant: Option<GpuVariantId>,
    /// What it reads and writes.
    pub access: AccessSet,
    /// Its successors, by rank.
    pub successors: Vec<NodeId>,
    /// What it kept of its plans and its runs, as `task.graph.get` gives it.
    pub activity: NodeActivity,
}

/// What a node of a graph installed kept of its last plan and of its runs: read as is by
/// `task.graph.get`, which flattens it into each of its nodes. `switched_off` is set by
/// `Scheduler::switch_system`; `total_ns` sums only the runs started with `task.node_timing`
/// on; `runs + skips` is the steps of the graph, but in a reading made while a run ends,
/// whose steps may be counted before its runs.
#[t3dd_command::command_result]
#[reflect(name = "task.graph_node_activity", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NodeActivity {
    /// The blocks of the plan the node last kept: 0 with no plan, or for a node that is not
    /// parallel. See `task.graph.get` for when a plan is kept.
    pub plan_blocks: u32,
    /// The rows of the plan the node last kept, when it gave them: absent with no plan.
    pub plan_rows: Option<u32>,
    /// The blocks of a batch in the plan the node last kept: 0 with no plan.
    pub batch_blocks: u32,
    /// The batches it ran in the last run ended.
    pub last_batches: u32,
    /// Its time in the last run ended, in nanoseconds: its batches, or its exclusive run,
    /// summed; 0 when it did not run in it (suspended, switched off, absent, its plan
    /// empty); none when `task.node_timing` was off at the start of that run.
    pub last_run_ns: Option<u64>,
    /// The cost learnt per row, in nanoseconds; 0: not learnt.
    pub cost_per_row_ns: f64,
    /// The batches past their budget.
    pub overruns: u32,
    /// The longest of them, in nanoseconds.
    pub longest_ns: u64,
    /// Whether it is suspended after a panic.
    pub suspended: bool,
    /// Whether it is switched off: it plans nothing until it is switched on.
    pub switched_off: bool,
    /// The steps it ran in, over the runs of the graph ended since it was compiled.
    pub runs: u64,
    /// The steps of those runs it did not run in (held, its module absent, its plan nothing,
    /// its bound thread gone, its task refused or its input taken before it ran, its run
    /// failed or ended before it).
    pub skips: u64,
    /// Its time summed over the runs ended it ran in timed, in nanoseconds; none until the
    /// first of them.
    pub total_ns: Option<u64>,
}

/// What compiles a graph without the scheduler in hand (`Scheduler::graph_compiler`), for a
/// work of the background that compiles while the owner of the scheduler keeps it. It holds a
/// copy of the two values it reads from `Scheduler`, which never change once the scheduler
/// started — the places of the participants, the clock — and compiles as `Scheduler` does;
/// binding and installing stay with `Scheduler` and the service lot. It holds nothing of the
/// shared state: kept past the stop, it keeps nothing of the scheduler alive. Its cost: a
/// copy of a count and of a clock.
#[derive(Clone, Copy, Debug)]
pub struct GraphCompiler {
    participant_slots: usize,
    clock: MonotonicClock,
}

impl GraphCompiler {
    /// Time 1 (§3.7): compiles `spec`, as `Scheduler::compile_graph` does.
    ///
    /// # Errors
    ///
    /// Those of `Scheduler::compile_graph`.
    pub fn compile_graph(&self, spec: GraphSpec) -> Result<CompiledGraph, GraphError> {
        compile(spec)
    }

    /// The places of the participants, as `Scheduler::participant_slots` gives them.
    pub fn participant_slots(&self) -> usize {
        self.participant_slots
    }

    /// The clock of the scheduler, as `Scheduler::clock` gives it.
    pub fn clock(&self) -> MonotonicClock {
        self.clock
    }
}

impl Scheduler {
    /// Time 1 (§3.7): compiles `spec`, off the frame and without the world. The same spec
    /// always gives the same graph.
    ///
    /// # Errors
    ///
    /// `task.graph_cycle`, `task.graph_band_inversion`, `task.graph_unknown_node`,
    /// `task.graph_too_large`,
    /// `task.gpu_variant_on_deterministic_node`, `task.milestone_with_presence`.
    pub fn compile_graph(&self, spec: GraphSpec) -> Result<CompiledGraph, GraphError> {
        compile(spec)
    }

    /// What compiles a graph without the scheduler in hand: a work of the background holds it.
    pub fn graph_compiler(&self) -> GraphCompiler {
        GraphCompiler {
            participant_slots: self.shared.participant_count(),
            clock: self.shared.clock,
        }
    }

    /// Reserves a slot of graph (§3.7): the table grows by a segment when it must. Off the
    /// frame.
    ///
    /// # Errors
    ///
    /// `task.too_many_graphs`.
    pub fn reserve_graph_slot(&self) -> Result<GraphSlot, GraphError> {
        self.shared.graphs.reserve()
    }

    /// Gives back the slot of a track removed: no run of it may be in flight; old tickets
    /// read it ended.
    ///
    /// # Errors
    ///
    /// `task.unknown_graph`, `task.graph_busy`.
    pub fn release_graph_slot(&self, slot: GraphSlot) -> Result<(), GraphError> {
        self.shared.graphs.release(&self.shared, slot)
    }

    /// Time 3 (§3.7): installs `graph` in `slot` — the graph of steps by node S6, the graph of
    /// service by the conductor between two lots of its track. A swap of pointer, no
    /// allocation, no compilation. A graph not bound cannot be installed:
    ///
    /// ```compile_fail,E0308
    /// # fn refused(scheduler: &t3dd_tasks::Scheduler, slot: t3dd_tasks::GraphSlot,
    /// #            graph: t3dd_tasks::CompiledGraph) {
    /// let _ = scheduler.install_graph(slot, graph);
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// `InstallRefused`, with the graph: `task.graph_busy` (a run in flight: a fault named,
    /// never a wait), `task.unknown_graph`, `task.inbox_too_small`.
    pub fn install_graph(&self, slot: GraphSlot, graph: BoundGraph) -> Result<(), InstallRefused> {
        self.shared
            .graphs
            .install(&self.shared, slot, graph.body)
            .map_err(|(error, body)| InstallRefused {
                error,
                graph: BoundGraph { body },
            })?;
        self.shared.signals.raise(
            crate::diagnostics::Signal::GraphInstalled,
            u64::from(slot.index),
        );
        Ok(())
    }

    /// Empties `slot` without giving it back: its reservation and its generation stay, so that
    /// no other track takes it, and the graph it held comes back (`None` for a slot already
    /// empty). A run of an empty slot is refused as for a slot without a graph. A swap of
    /// pointer, no allocation, off the frame.
    ///
    /// # Errors
    ///
    /// `task.graph_busy` (a run in flight: a fault named, never a wait), `task.unknown_graph`,
    /// `task.graph_retired_full`.
    pub fn clear_graph(&self, slot: GraphSlot) -> Result<Option<BoundGraph>, GraphError> {
        Ok(self
            .shared
            .graphs
            .clear(&self.shared, slot)?
            .map(|body| BoundGraph { body }))
    }

    /// Registers a port of end (§3.8): once, off the frame; each run carries only its id.
    ///
    /// # Errors
    ///
    /// `task.port_table_full`.
    pub fn register_port(&self, port: Arc<dyn CompletionPort>) -> Result<PortId, GraphError> {
        self.shared.graphs.register_port(port)
    }

    /// Unregisters a port of end: no run in flight may use it.
    ///
    /// # Errors
    ///
    /// `task.unknown_port`, `task.graph_busy` while a run ends through it.
    pub fn unregister_port(&self, port: PortId) -> Result<(), GraphError> {
        self.shared.graphs.unregister_port(port)
    }

    /// Ends a milestone of a run in flight (§3.7): once per step; its end is played by a
    /// worker, in the band of the milestone.
    ///
    /// # Errors
    ///
    /// `task.unknown_graph` (not a milestone of the graph installed); `task.milestone_refused`
    /// (no run of the graph in flight, or a signal already in this step); `task.queue_full`.
    pub fn signal_milestone(&self, milestone: MilestoneRef) -> Result<(), GraphError> {
        let shared = &self.shared;
        let state = shared.graphs.reserved(milestone.slot)?;
        // The cell of the body held, shared, until the signal is posted or withdrawn: a release
        // or an installation, which reads the signals with the cell held exclusively, sees this
        // one counted, or it finds the cell taken.
        let cell = state.body.try_borrow().map_err(|_| GraphError::Busy)?;
        let body = cell.as_ref().ok_or(GraphError::UnknownGraph)?;
        let index = milestone.node.0 as usize;
        let node = body
            .nodes
            .get(index)
            .filter(|node| matches!(node.task, NodeTask::Milestone))
            .ok_or(GraphError::UnknownGraph)?;
        let node_state = body.state.get(index).ok_or(GraphError::UnknownGraph)?;
        // Only while a run is in flight, while the milestone still waits in the step in
        // flight, and once per step: the signal is taken in the word of the milestone by one
        // exchange that checks the mark of the step; it carries that
        // mark, and a signal of a step gone is dropped. Counted in flight until it is played
        // or refused: no installation reads it with another body.
        let run = &state.run;
        let Some(mark) = accept_signal(
            &run.signals,
            &run.busy,
            &run.step_mark,
            &node_state.milestone,
        ) else {
            return Err(GraphError::MilestoneRefused);
        };
        let (start, end) = mark_as_range(mark);
        let word = TaskRef::graph(GraphWork::Node {
            slot: milestone.slot.index,
            node: milestone.node.0,
            start,
            end,
        });
        match post_ref(shared, word, node.band, Poster::Outside, true) {
            Route::Queued | Route::RunNow => Ok(()),
            Route::Refused => {
                // Not posted: it does not count, the next signal is taken.
                withdraw_signal(&run.signals, &node_state.milestone, mark);
                Err(GraphError::Task(TaskError::QueueFull))
            }
        }
    }

    /// The nodes of the graph installed in `slot`, for `task.graph.get`. Off the frame: it
    /// allocates.
    ///
    /// # Errors
    ///
    /// `task.unknown_graph`.
    pub fn graph_nodes(&self, slot: GraphSlot) -> Result<Vec<NodeReading>, GraphError> {
        let state = self.shared.graphs.reserved(slot)?;
        let body = state.body.try_borrow().map_err(|_| GraphError::Busy)?;
        let body = body.as_ref().ok_or(GraphError::UnknownGraph)?;
        Ok(body
            .nodes
            .iter()
            .zip(body.state.iter())
            .enumerate()
            .map(|(rank, (node, state))| {
                let rank = t3dd_base::saturated_u32(rank);
                // The plan of a parallel node and its batch, read at once, as its last
                // planning posed them; none otherwise, nor when it planned nothing.
                let (plan, batch) = match node.task {
                    NodeTask::Parallel(_) => state.plan(),
                    NodeTask::Exclusive(_) | NodeTask::Milestone => (super::body::NO_PLAN, 0),
                };
                let (plan_blocks, plan_rows, batch_blocks) = if plan.blocks > 0 {
                    (plan.blocks, plan.rows, batch)
                } else {
                    (0, None, 0)
                };
                let (runs, skips) = body.runs_and_skips(state);
                NodeReading {
                    rank: NodeRank(rank),
                    name: node.name,
                    module: node.module,
                    band: node.band,
                    kind: match node.task {
                        NodeTask::Parallel(_) => "parallel",
                        NodeTask::Exclusive(_) => "exclusive",
                        NodeTask::Milestone => "milestone",
                    },
                    origin: node.origin,
                    determinism: node.determinism,
                    gpu_variant: node.gpu_variant,
                    access: node.access.clone(),
                    successors: body
                        .successors(rank)
                        .iter()
                        .map(|next| NodeRank(*next))
                        .collect(),
                    activity: NodeActivity {
                        plan_blocks,
                        plan_rows,
                        batch_blocks,
                        last_batches: state.last_batches.load(Ordering::Relaxed),
                        last_run_ns: Some(state.last_ns.load(Ordering::Relaxed))
                            .filter(|took| *took != super::body::NOT_TIMED),
                        cost_per_row_ns: f64::from_bits(state.cost_per_row.load(Ordering::Relaxed)),
                        overruns: state.overruns.load(Ordering::Relaxed),
                        longest_ns: state.longest_ns.load(Ordering::Relaxed),
                        suspended: state.is_suspended(),
                        switched_off: state.is_switched_off(),
                        runs,
                        skips,
                        total_ns: Some(state.total_ns.load(Ordering::Relaxed))
                            .filter(|total| *total != NOT_TIMED),
                    },
                }
            })
            .collect())
    }

    /// The `runs` of each node of the graph installed in `slot`, by rank, each with the steps
    /// of the graph read after it, raw — no bound at zero —, as `task.graph.get` reads them:
    /// for the tests that check a reading never finds more runs than steps. Off the frame: it
    /// allocates.
    ///
    /// # Errors
    ///
    /// `task.unknown_graph`; `task.graph_busy` while an installation holds the body.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn graph_runs_and_steps(&self, slot: GraphSlot) -> Result<Vec<(u64, u64)>, GraphError> {
        let state = self.shared.graphs.reserved(slot)?;
        let body = state.body.try_borrow().map_err(|_| GraphError::Busy)?;
        let body = body.as_ref().ok_or(GraphError::UnknownGraph)?;
        Ok(body
            .state
            .iter()
            .map(|node| body.runs_and_steps(node))
            .collect())
    }

    /// The systems suspended after a panic (§3.24), in every graph installed. Off
    /// the frame: it allocates.
    pub fn suspended_systems(&self) -> Vec<SuspendedSystem> {
        let mut found = Vec::new();
        self.shared.graphs.each_body(|slot, _, body| {
            for (rank, (node, node_state)) in body.nodes.iter().zip(body.state.iter()).enumerate() {
                if node_state.is_suspended() {
                    found.push(SuspendedSystem {
                        slot,
                        node: NodeRank(t3dd_base::saturated_u32(rank)),
                        name: node.name,
                        module: node.module,
                        step: node_state.suspended_step.load(Ordering::Relaxed),
                    });
                }
            }
        });
        found
    }

    /// Resumes a system suspended after a panic: it runs again from the next step, unless it
    /// is switched off, which a resume never undoes.
    ///
    /// # Errors
    ///
    /// `task.unknown_graph`, `task.system_not_suspended`.
    pub fn resume_system(&self, slot: GraphSlot, node: NodeId) -> Result<(), GraphError> {
        let state = self.shared.graphs.reserved(slot)?;
        let body = state.body.try_borrow().map_err(|_| GraphError::Busy)?;
        let body = body.as_ref().ok_or(GraphError::UnknownGraph)?;
        let node_state = body
            .state
            .get(node.0 as usize)
            .ok_or(GraphError::UnknownGraph)?;
        if node_state.resume() {
            Ok(())
        } else {
            Err(GraphError::SystemNotSuspended)
        }
    }

    /// Switches system `node` of the graph installed in `slot` off (`on` false) or on again
    /// (amendment 50 point 2): a switched-off system plans nothing from its next plan, as a
    /// suspended one, until it is switched on; switching on never resumes a system suspended
    /// after a panic. Whether its state changed. No lock, no allocation: one exchange on the
    /// word that holds the node. Called outside a step of that graph, or at its first node.
    ///
    /// # Errors
    ///
    /// `task.unknown_graph`; `task.node_not_a_system` for a node the engine poses (of the
    /// template of the step or of the service) and for a milestone; `task.graph_busy` while an
    /// installation holds the body.
    pub fn switch_system(
        &self,
        slot: GraphSlot,
        node: NodeId,
        on: bool,
    ) -> Result<bool, GraphError> {
        let state = self.shared.graphs.reserved(slot)?;
        let body = state.body.try_borrow().map_err(|_| GraphError::Busy)?;
        let body = body.as_ref().ok_or(GraphError::UnknownGraph)?;
        let at = node.0 as usize;
        let (Some(spec), Some(node_state)) = (body.nodes.get(at), body.state.get(at)) else {
            return Err(GraphError::UnknownGraph);
        };
        // A milestone ends by its signal, never by a plan: switched off, it would end on the
        // spot and release its successors without its signal.
        if spec.origin != NodeOrigin::System || matches!(spec.task, NodeTask::Milestone) {
            return Err(GraphError::NodeNotASystem);
        }
        Ok(node_state.switch(on))
    }
}

/// The node a task of a graph runs for, as its context carries it: the slot, the node, and its
/// counter of units, reached through the body the participant runs (no borrow of the slot).
#[derive(Clone, Copy)]
pub(crate) struct NodeOfTask<'t> {
    pub(crate) slot: u32,
    pub(crate) node: u32,
    pub(crate) units: &'t core::sync::atomic::AtomicU32,
}

/// Posts a child of the node `ctx` runs (§3.7, nesting): counted in the node, which ends only
/// after it. Outside a node, a task of fixed payload in the band of the task.
pub(crate) fn spawn_child(
    ctx: &TaskContext<'_>,
    kind: &'static TaskKind,
    payload: TaskPayload,
) -> Result<(), TaskError> {
    let Some(NodeOfTask { slot, node, units }) = ctx.node else {
        return ctx.spawn_fixed(kind, payload, ctx.band);
    };
    let shared = ctx.shared;
    units.fetch_add(1, Ordering::AcqRel);
    let posted = match shared.pool.put(PooledTask::Fixed { kind, payload }) {
        Ok(posted) => posted,
        Err(_) => {
            units.fetch_sub(1, Ordering::AcqRel);
            return Err(TaskError::PoolFull);
        }
    };
    let word = TaskRef::graph(GraphWork::Child {
        slot,
        node,
        pooled: posted.slot,
    });
    match post_ref(
        shared,
        word,
        ctx.band,
        Poster::Participant(ctx.participant),
        true,
    ) {
        Route::Queued => Ok(()),
        Route::RunNow => {
            // Every queue full: run here, with its node; the batch that posted it still holds
            // its units, so this never ends the node. Its panic is the batch's.
            let panicked = run_pooled(
                shared,
                ctx.participant,
                ctx.band,
                ctx.scratch,
                posted.slot,
                ctx.node,
            );
            units.fetch_sub(1, Ordering::AcqRel);
            if let Some(payload) = panicked {
                std::panic::resume_unwind(payload);
            }
            Ok(())
        }
        Route::Refused => {
            drop(shared.pool.take(posted.slot));
            shared.pool.finish(posted.slot);
            units.fetch_sub(1, Ordering::AcqRel);
            Err(TaskError::QueueFull)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use t3dd_topology::CpuTopology;

    use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    use t3dd_base::test_support::Lift;

    use crate::graph::{
        GraphError, GraphSlot, GraphSpec, NodeKind, NodeSpec, RunOutcome, VersionBase,
    };
    use crate::participant::{
        AttachedRole, AttachedThread, Count, RunWait, Scheduler, SchedulerConfig, TaskContext,
        TaskHandle, WaitReport,
    };
    use crate::queue::Band;
    use crate::test_support::{FinishingNode, IdleBlocks, start_without_workers};
    use crate::threads::{CoreOccupancy, NoThreads};

    /// A slot emptied keeps its place; its run
    /// is refused until a graph is installed in it again, and the graph comes back.
    #[test]
    fn a_cleared_slot_keeps_its_place() {
        let Ok(topology) = CpuTopology::given_one_level(1) else {
            panic!("no topology");
        };
        let Ok(scheduler) = start_without_workers(&topology, Box::new(NoThreads)) else {
            panic!("no scheduler");
        };
        let Ok(mut me) = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
        else {
            panic!("not attached");
        };
        let spec = GraphSpec::new(
            "test",
            vec![NodeSpec::new(
                "finishes",
                t3dd_base::test_support::TEST_MODULE,
                NodeKind::Exclusive(Box::new(FinishingNode)),
            )],
        );
        let (Ok(slot), Ok(compiled)) = (
            scheduler.reserve_graph_slot(),
            scheduler.compile_graph(spec),
        ) else {
            panic!("no slot or no graph");
        };
        let Ok(bound) = compiled.bind(&mut ()) else {
            panic!("not bound");
        };
        assert!(scheduler.install_graph(slot, bound).is_ok());
        let run = |me: &mut AttachedThread| {
            me.run_graph(slot, Band::Frame, VersionBase(0))
                .map(|ticket| me.wait(ticket))
        };
        assert_eq!(run(&mut me), Ok(Ok(RunWait::Finished(RunOutcome::Done))));
        let Ok(Some(back)) = scheduler.clear_graph(slot) else {
            panic!("the graph comes back");
        };
        // Empty: its run refused, its place kept, emptied again for nothing.
        assert_eq!(run(&mut me).err(), Some(GraphError::UnknownGraph));
        let Ok(other) = scheduler.reserve_graph_slot() else {
            panic!("no other slot");
        };
        assert_ne!(other.index, slot.index);
        assert!(matches!(scheduler.clear_graph(slot), Ok(None)));
        // The same slot takes the graph again, and runs it.
        assert!(scheduler.install_graph(slot, back).is_ok());
        assert_eq!(run(&mut me), Ok(Ok(RunWait::Finished(RunOutcome::Done))));
    }

    /// The count of the shared ownership of a graph does not move in steady state: a
    /// thousand runs without an installation leave it where the first one put it (one clone
    /// in the cache of the participant).
    #[test]
    fn graph_count_steady() {
        let Ok(topology) = CpuTopology::given_one_level(1) else {
            panic!("no topology");
        };
        let Ok(scheduler) = start_without_workers(&topology, Box::new(NoThreads)) else {
            panic!("no scheduler");
        };
        let Ok(mut me) = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
        else {
            panic!("not attached");
        };
        let spec = GraphSpec::new(
            "test",
            vec![NodeSpec::new(
                "finishes",
                t3dd_base::test_support::TEST_MODULE,
                NodeKind::Exclusive(Box::new(FinishingNode)),
            )],
        );
        let Ok(slot) = scheduler.reserve_graph_slot() else {
            panic!("no slot");
        };
        let Ok(compiled) = scheduler.compile_graph(spec) else {
            panic!("not compiled");
        };
        let Ok(bound) = compiled.bind(&mut ()) else {
            panic!("not bound");
        };
        assert!(scheduler.install_graph(slot, bound).is_ok());
        let count = || {
            let state = scheduler.shared.graphs.slot(slot.index);
            state
                .and_then(|state| {
                    state
                        .body
                        .try_borrow()
                        .ok()?
                        .as_ref()
                        .map(Arc::strong_count)
                })
                .unwrap_or(0)
        };
        let mut run = || {
            let Ok(ticket) = me.run_graph(slot, Band::Frame, VersionBase(0)) else {
                panic!("refused");
            };
            assert_eq!(me.wait(ticket), Ok(RunWait::Finished(RunOutcome::Done)));
        };
        run();
        let after_first = count();
        assert_eq!(after_first, 2, "the slot, and the cache of the participant");
        for _ in 0..1_000 {
            run();
        }
        assert_eq!(count(), after_first);
    }

    /// A scheduler with `frame` workers of frame and one of service on a machine of `frame + 1`
    /// cores (none at all for 0), the probe off, and the calling thread attached as a
    /// participant.
    fn started(frame: u32) -> (Scheduler, AttachedThread) {
        let config = SchedulerConfig::for_tests(frame, u32::from(frame > 0));
        let cores = t3dd_base::saturated_u16_of_u32(frame + 1);
        let Ok(topology) = CpuTopology::given_one_level(cores) else {
            panic!("no topology");
        };
        let scheduler = if frame == 0 {
            Scheduler::start_with(&config, &topology, Box::new(NoThreads))
        } else {
            Scheduler::start(&config, &topology)
        };
        let Ok(scheduler) = scheduler else {
            panic!("no scheduler");
        };
        let Ok(me) = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
        else {
            panic!("not attached");
        };
        (scheduler, me)
    }

    /// The bodies of the graph of the test of wakes, dropped (that test alone uses
    /// [`counted_blocks`]).
    static RETIRED: AtomicU64 = AtomicU64::new(0);

    /// A parallel node of eight blocks that does nothing; its drop counted.
    fn counted_blocks() -> IdleBlocks {
        IdleBlocks::counted(8, || {
            RETIRED.fetch_add(1, Ordering::AcqRel);
        })
    }

    /// A graph of parallel blocks, then a node that finishes.
    fn blocks_then_finish() -> GraphSpec {
        GraphSpec::new(
            "test",
            vec![
                NodeSpec::new(
                    "blocks",
                    t3dd_base::test_support::TEST_MODULE,
                    NodeKind::Parallel(Box::new(counted_blocks())),
                ),
                NodeSpec::new(
                    "finishes",
                    t3dd_base::test_support::TEST_MODULE,
                    NodeKind::Exclusive(Box::new(FinishingNode)),
                ),
            ],
        )
    }

    /// A graph of one node that finishes.
    fn finishes() -> GraphSpec {
        GraphSpec::new(
            "test",
            vec![NodeSpec::new(
                "finishes",
                t3dd_base::test_support::TEST_MODULE,
                NodeKind::Exclusive(Box::new(FinishingNode)),
            )],
        )
    }

    /// Compiles, binds and installs `spec` in `slot`.
    fn install_in(scheduler: &Scheduler, slot: GraphSlot, spec: GraphSpec) {
        let Ok(compiled) = scheduler.compile_graph(spec) else {
            panic!("not compiled");
        };
        let Ok(bound) = compiled.bind(&mut ()) else {
            panic!("not bound");
        };
        assert!(scheduler.install_graph(slot, bound).is_ok());
    }

    /// One run of `slot`, waited for.
    fn run_once(me: &mut AttachedThread, slot: GraphSlot, band: Band) {
        let Ok(ticket) = me.run_graph(slot, band, VersionBase(0)) else {
            panic!("refused");
        };
        assert_eq!(me.wait(ticket), Ok(RunWait::Finished(RunOutcome::Done)));
    }

    /// Once a replacement is done with, nobody is woken to clean a cache: a thousand runs
    /// after it wake no one for that.
    #[test]
    fn no_wake_to_clean_caches_in_steady_state() {
        let (scheduler, mut me) = started(3);
        let Ok(slot) = scheduler.reserve_graph_slot() else {
            panic!("no slot");
        };
        install_in(&scheduler, slot, blocks_then_finish());
        for _ in 0..50 {
            run_once(&mut me, slot, Band::Frame);
        }
        install_in(&scheduler, slot, blocks_then_finish());
        // A run between two looks, kept in the fact waited for.
        assert!(t3dd_base::test_support::until_within(
            t3dd_base::test_support::TEST_WAIT_LIMIT,
            core::time::Duration::ZERO,
            &mut || {
                let retired = RETIRED.load(Ordering::Acquire) > 0;
                if !retired {
                    run_once(&mut me, slot, Band::Frame);
                }
                retired
            }
        ));
        let wakes = &scheduler.shared.graphs.retire_wakes;
        let before = wakes.load(Ordering::Relaxed);
        for _ in 0..1_000 {
            run_once(&mut me, slot, Band::Frame);
        }
        assert_eq!(wakes.load(Ordering::Relaxed) - before, 0);
    }

    /// Nine graphs in turn, more than a fixed cache of eight would hold: the cache of a
    /// participant follows the graphs living, and misses none once it met them all. One
    /// participant, the calling thread, so that every graph is met before the count.
    #[test]
    fn nine_graphs_in_turn_never_miss_the_cache() {
        let (scheduler, mut me) = started(0);
        let slots: Vec<GraphSlot> = (0..9)
            .map(|_| {
                let Ok(slot) = scheduler.reserve_graph_slot() else {
                    panic!("no slot");
                };
                install_in(&scheduler, slot, finishes());
                slot
            })
            .collect();
        for _ in 0..2 {
            for &slot in &slots {
                run_once(&mut me, slot, Band::Frame);
            }
        }
        let misses = &scheduler.shared.graphs.cache_misses;
        let before = misses.load(Ordering::Relaxed);
        for _ in 0..50 {
            for &slot in &slots {
                run_once(&mut me, slot, Band::Frame);
            }
        }
        assert_eq!(misses.load(Ordering::Relaxed) - before, 0);
    }

    /// A slot whose body a reader holds is not given back by half: refused as busy, and
    /// given back whole once the reader let go.
    #[test]
    fn a_slot_held_by_a_reader_is_released_whole_or_not_at_all() {
        let (scheduler, _me) = started(1);
        let Ok(slot) = scheduler.reserve_graph_slot() else {
            panic!("no slot");
        };
        install_in(&scheduler, slot, finishes());
        let Some(state) = scheduler.shared.graphs.slot(slot.index) else {
            panic!("no state");
        };
        let held = state.body.try_borrow();
        assert!(held.is_ok());
        assert_eq!(scheduler.release_graph_slot(slot), Err(GraphError::Busy));
        drop(held);
        assert_eq!(scheduler.release_graph_slot(slot), Ok(()));
    }

    /// A graph of one parallel node of eight blocks that does nothing, in `band`.
    fn halves(band: Band) -> GraphSpec {
        let mut node = NodeSpec::new(
            "halves",
            t3dd_base::test_support::TEST_MODULE,
            NodeKind::Parallel(Box::new(IdleBlocks::new(8))),
        );
        node.band = band;
        GraphSpec::new("test", vec![node])
    }

    /// A run played to its end by the attached thread alone, in each band of a frame: it cuts
    /// its node in halves, puts them in its own queue and takes the last one back itself, then
    /// leaves its wait on the run ended, without a take that finds its queue empty. The bit of
    /// its queue leaves the mask all the same, and nothing of a frame is in flight after: the
    /// speed probe and the measure of the levels may run at the next sleep of a frame worker.
    #[test]
    fn nothing_of_a_frame_in_flight_after_a_run_on_the_attached_thread() {
        for band in [Band::Frame, Band::Urgent] {
            let (scheduler, mut me) = started(0);
            let Ok(slot) = scheduler.reserve_graph_slot() else {
                panic!("no slot");
            };
            install_in(&scheduler, slot, halves(band));
            run_once(&mut me, slot, band);
            assert!(
                scheduler.shared.band_masks[band.rank()].is_empty(Ordering::Acquire),
                "the bit of its queue left the mask: {band:?}"
            );
            assert!(!scheduler.shared.frame_queued(), "{band:?}");
            assert!(!scheduler.shared.frame_in_flight(), "{band:?}");
        }
    }

    /// An attached thread that plays a run by pumps of no budget, one task each: the pump that
    /// takes back the last task of its own queue stops on its budget, and the bit of that
    /// queue leaves the mask there.
    #[test]
    fn a_pump_stopped_on_its_budget_leaves_no_bit() {
        let (scheduler, mut me) = started(0);
        let Ok(slot) = scheduler.reserve_graph_slot() else {
            panic!("no slot");
        };
        install_in(&scheduler, slot, halves(Band::Frame));
        let Ok(ticket) = me.run_graph(slot, Band::Frame, VersionBase(0)) else {
            panic!("refused");
        };
        let mut pumps = 0_u32;
        while me.is_done(ticket).is_none() {
            pumps += 1;
            assert!(pumps < 1_000, "the run ends");
            let report = me.pump(t3dd_base::NanoDuration(0));
            assert!(
                report.is_ok_and(|report| report.ran > 0),
                "a task at each pump"
            );
        }
        assert!(
            scheduler.shared.band_masks[Band::Frame.rank()].is_empty(Ordering::Acquire),
            "the bit of its queue left the mask"
        );
    }

    /// What a background task of the test read of `should_yield`, and whether it ran.
    static YIELDED: AtomicU64 = AtomicU64::new(0);
    static ASKED: AtomicU64 = AtomicU64::new(0);

    /// A task of the band of service that asks whether it should give the hand back.
    fn asks_to_yield(ctx: &TaskContext<'_>, _: crate::fixed::TaskPayload) {
        if ctx.should_yield() {
            YIELDED.fetch_add(1, Ordering::AcqRel);
        }
        ASKED.fetch_add(1, Ordering::AcqRel);
    }

    static ASKS_TO_YIELD: crate::fixed::TaskKind = crate::fixed::TaskKind {
        name: "test.asks_to_yield",
        run: asks_to_yield,
    };

    /// An attached thread that launches image after image and only reads `is_done` — neither
    /// pump nor wait: what it launches goes on the global shelf,
    /// a worker takes it, and no bit of its own queue is ever posed.
    /// Between two images, while a run of its own is open beside them, nothing of a frame
    /// waits, and a task of the background does not give the hand back.
    #[test]
    fn a_thread_that_launches_and_never_comes_back_leaves_no_bit() {
        let (scheduler, mut me) = started(1);
        let Some(place) = me.id().map(|id| id.0) else {
            panic!("a participant");
        };
        let Ok(slot) = scheduler.reserve_graph_slot() else {
            panic!("no slot");
        };
        install_in(&scheduler, slot, halves(Band::Frame));
        // A run open beside the images: a bit posed would be taken for work.
        scheduler.open_frame_run();
        for _ in 0..5 {
            let Ok(ticket) = me.run_graph(slot, Band::Frame, VersionBase(0)) else {
                panic!("refused");
            };
            // Until the run ended, every place is idle and no bit stays: a worker that took
            // back its last half writes `running` before the empty take that removes its bit.
            wait_until(
                &|| {
                    me.is_done(ticket).is_some()
                        && idle(&scheduler)
                        && !scheduler.shared.frame_queued()
                },
                "the run ends and no bit stays",
            );
            assert!(
                !posed(&scheduler, Band::Frame, place),
                "no bit of the queue of the thread"
            );
        }
        // A task of the background between two images: it is not told to give the hand back.
        let asked = ASKED.load(Ordering::Acquire);
        let Ok(()) = scheduler.spawn_fixed(
            &ASKS_TO_YIELD,
            crate::fixed::TaskPayload::default(),
            Band::Service,
        ) else {
            panic!("posted");
        };
        wait_until(&|| ASKED.load(Ordering::Acquire) != asked, "the task runs");
        assert_eq!(YIELDED.load(Ordering::Acquire), 0, "not told to yield");
        scheduler.close_frame_run();
    }

    /// Waits until `done`, the wait of the tests of the workers: the test fails on `what` past
    /// its bound.
    fn wait_until(done: &dyn Fn() -> bool, what: &str) {
        assert!(crate::participant::until(done), "{what}");
    }

    /// Whether no place runs a task now.
    fn idle(scheduler: &Scheduler) -> bool {
        scheduler
            .shared
            .slots
            .iter()
            .all(|slot| slot.state.running.load(Ordering::Acquire) == 0)
    }

    /// Whether the bit of `place` is posed in `mask`.
    fn holds(mask: &crate::queue::ParticipantMask, place: usize) -> bool {
        let mut posed = false;
        mask.each_from(0, usize::MAX, crate::queue::Within::All, |at| {
            posed |= at == place;
            !posed
        });
        posed
    }

    /// Whether the bit of `place` is posed in the mask of `band`.
    fn posed(scheduler: &Scheduler, band: Band, place: usize) -> bool {
        holds(&scheduler.shared.band_masks[band.rank()], place)
    }

    /// Whether `place` sleeps among the frame family: an attached thread whose wait is
    /// registered and whose sleeper bit is posed, about to park.
    fn asleep(scheduler: &Scheduler, place: usize) -> bool {
        holds(
            &scheduler.shared.sleep.sleepers[crate::participant::Family::Frame.rank()],
            place,
        )
    }

    /// Between two runs, a bit posed on an empty queue says nothing: the queue behind it is
    /// read; while a run is open, it is taken for work, without reading the queue.
    #[test]
    fn a_bit_on_an_empty_queue_counts_only_while_a_run_is_open() {
        let (scheduler, me) = started(0);
        let Some(place) = me.id().map(|id| id.0) else {
            panic!("a participant");
        };
        scheduler.shared.band_masks[Band::Frame.rank()].insert_owned(place);
        assert!(posed(&scheduler, Band::Frame, place));
        assert!(
            !scheduler.shared.frame_queued(),
            "between runs: nothing waits"
        );
        scheduler.open_frame_run();
        assert!(
            scheduler.shared.frame_queued(),
            "a run open: the bit counts"
        );
        scheduler.close_frame_run();
    }

    /// Whether the frame worker of the test of a full shelf is held, and released.
    static HELD: AtomicU64 = AtomicU64::new(0);
    static RELEASED: AtomicBool = AtomicBool::new(false);

    /// Holds the thread that runs it until the test releases it.
    fn hold(_: &TaskContext<'_>, _: crate::fixed::TaskPayload) {
        hold_until(&HELD, &RELEASED);
    }

    /// Raises `held`, then holds the calling thread until `released` rises, raised by the guard
    /// (`Lift`) as it falls, whatever way the test ends; at most the bound of a whole test, as a
    /// last resort, above every wait of the test: never by itself before the test saw what it
    /// must.
    fn hold_until(held: &AtomicU64, released: &AtomicBool) {
        held.store(1, Ordering::Release);
        t3dd_base::test_support::held_until(released);
    }

    static HOLD: crate::fixed::TaskKind = crate::fixed::TaskKind {
        name: "test.hold",
        run: hold,
    };

    /// The global shelf small and full: the attached thread runs the start of its run here, and the
    /// start posts its halves in its own queue, which a worker then empties. The thread only reads
    /// `is_done`: at its next launch, the bit of its queue leaves the mask. Its flag of a bit left
    /// rises with the halves posted, and falls at that launch; a post then leaves it down.
    #[test]
    fn a_start_run_here_leaves_no_bit_after_the_next_launch() {
        let mut config = SchedulerConfig::for_tests(1, 0);
        config.global_queue_slots =
            Count::Set(*crate::commands::TaskSettings::GLOBAL_QUEUE_SLOTS_RANGE.start());
        let Ok(topology) = CpuTopology::given_one_level(2) else {
            panic!("no topology");
        };
        let Ok(scheduler) = Scheduler::start(&config, &topology) else {
            panic!("no scheduler");
        };
        let Ok(mut me) = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
        else {
            panic!("not attached");
        };
        let Some(place) = me.id().map(|id| id.0) else {
            panic!("a participant");
        };
        let Ok(slot) = scheduler.reserve_graph_slot() else {
            panic!("no slot");
        };
        install_in(&scheduler, slot, halves(Band::Frame));
        // The frame worker held, then the global shelf filled. The guard falls before the
        // scheduler.
        let release = Lift::releasing(&RELEASED);
        let Ok(()) =
            scheduler.spawn_fixed(&HOLD, crate::fixed::TaskPayload::default(), Band::Frame)
        else {
            panic!("posted");
        };
        wait_until(&|| HELD.load(Ordering::Acquire) == 1, "the worker is held");
        for _ in 0..scheduler.status().global_queue_slots {
            let Ok(()) = scheduler.spawn_fixed(
                &crate::test_support::DOES_NOTHING,
                crate::fixed::TaskPayload::default(),
                Band::Frame,
            ) else {
                panic!("posted");
            };
        }
        // The shelf full: the start runs here, its halves go in the thread's own queue.
        let Ok(first) = me.run_graph(slot, Band::Frame, VersionBase(0)) else {
            panic!("refused");
        };
        assert!(posed(&scheduler, Band::Frame, place), "its halves posted");
        assert!(me.bits_left(), "the flag rises with the halves posted");
        // The worker released empties the shelf, then steals the halves.
        drop(release);
        wait_until(
            &|| me.is_done(first).is_some() && idle(&scheduler),
            "the first run ends",
        );
        // The next launch: the bit of its queue, emptied by the worker, leaves the mask.
        let Ok(second) = me.run_graph(slot, Band::Frame, VersionBase(0)) else {
            panic!("refused");
        };
        wait_until(
            &|| me.is_done(second).is_some() && idle(&scheduler),
            "the second run ends",
        );
        assert!(
            !posed(&scheduler, Band::Frame, place),
            "no bit of the thread stays"
        );
        assert!(!me.bits_left(), "the flag falls at the launch");
        // A post on the shelf, room on it again: the flag stays down.
        let Ok(()) = me.spawn_fixed(
            &crate::test_support::DOES_NOTHING,
            crate::fixed::TaskPayload::default(),
            Band::Frame,
        ) else {
            panic!("posted");
        };
        assert!(!me.bits_left(), "a post leaves the flag down");
    }

    /// The posts of `leaves` refused: a panic inside a task would be caught there, and
    /// seen only later as a task that never left.
    static LEFT_REFUSED: AtomicU64 = AtomicU64::new(0);

    /// A task of the background, run by the attached thread, that posts a task of a frame in
    /// the thread's own queue: what a wait or a pump leaves behind when it stops.
    fn leaves_a_task(scheduler: &Scheduler) -> TaskHandle {
        let Ok(handle) = scheduler.spawn_boxed(
            Band::Service,
            crate::fixed::TaskTraits::default(),
            Box::new(|ctx: &TaskContext<'_>| leaves(ctx, crate::fixed::TaskPayload::default())),
        ) else {
            panic!("posted");
        };
        handle
    }

    /// Fails at once, with its cause, when a task of `leaves_a_task` that ran saw its post
    /// refused.
    fn left_posted() {
        assert_eq!(
            LEFT_REFUSED.load(Ordering::Acquire),
            0,
            "the task of a frame is posted in the thread's own queue"
        );
    }

    /// The flag of a bit left rises at the end of a wait and of a pump stopped on its budget
    /// when a task stays in the thread's own queue, and falls at a
    /// pump that ends at rest. The thread is alone: no worker takes
    /// what it posted.
    #[test]
    fn a_wait_and_a_pump_on_its_budget_raise_the_flag_and_a_pump_at_rest_lowers_it() {
        let (scheduler, mut me) = started(0);
        let Some(place) = me.id().map(|id| id.0) else {
            panic!("a participant");
        };
        let _ = leaves_a_task(&scheduler);
        let report = me.pump(t3dd_base::NanoDuration(0));
        assert_eq!(
            report.map(|report| report.ran),
            Ok(1),
            "one task at a pump of no budget"
        );
        left_posted();
        assert!(posed(&scheduler, Band::Frame, place), "its task left");
        assert!(me.bits_left(), "a pump on its budget raises the flag");
        let report = me.pump(t3dd_base::NanoDuration(u64::MAX));
        assert!(
            report.is_ok_and(|report| report.idle),
            "the pump ends at rest"
        );
        assert!(!posed(&scheduler, Band::Frame, place), "no bit stays");
        assert!(!me.bits_left(), "a pump at rest lowers the flag");
        let handle = leaves_a_task(&scheduler);
        assert_eq!(me.wait_task(handle), Ok(WaitReport::Done));
        left_posted();
        assert!(posed(&scheduler, Band::Frame, place), "its task left");
        assert!(me.bits_left(), "a wait raises the flag");
        let report = me.pump(t3dd_base::NanoDuration(u64::MAX));
        assert!(
            report.is_ok_and(|report| report.idle),
            "the pump ends at rest"
        );
        assert!(!me.bits_left(), "a pump at rest lowers the flag");
    }

    /// The reads of its own queues and of the masks the calling thread made so far.
    fn frame_bits_reads() -> u32 {
        crate::participant::FRAME_BITS_READS.with(core::cell::Cell::get)
    }

    /// A wait that answers "not yet" — the caller may not block — leaves on a search that found
    /// nothing: it lowers the flag of a bit left without reading its queues again, and leaves no
    /// bit posed. Another attached thread holds the task waited for; the waiting thread first runs
    /// the task left in its own queue, its flag up.
    #[test]
    fn a_wait_not_yet_lowers_the_flag_without_reading_its_queues() {
        let (scheduler, mut me) = started(0);
        let held = Arc::new(AtomicU64::new(0));
        let released = Arc::new(AtomicBool::new(false));
        let handle = held_task(&scheduler, &held, &released);
        std::thread::scope(|scope| {
            // It falls before the scope joins the other thread, the test failing or not.
            let release = Lift::releasing(&released);
            scope.spawn(|| {
                let Ok(mut other) = scheduler.attach_current_thread(
                    AttachedRole::Participant("other"),
                    CoreOccupancy::Sleeping,
                ) else {
                    panic!("not attached");
                };
                let _ = other.pump(t3dd_base::NanoDuration(u64::MAX));
            });
            wait_until(
                &|| held.load(Ordering::Acquire) != 0,
                "the other thread holds the task",
            );
            let _ = leaves_a_task(&scheduler);
            let _ = me.pump(t3dd_base::NanoDuration(0));
            left_posted();
            assert!(me.bits_left(), "a task left in its own queue, the flag up");
            let reads = frame_bits_reads();
            assert_eq!(me.wait_task(handle), Ok(WaitReport::NotYet));
            left_without_reading(&scheduler, &me, reads);
            drop(release);
        });
    }

    /// A task of service that holds the thread that runs it until `released` rises.
    fn held_task(
        scheduler: &Scheduler,
        held: &Arc<AtomicU64>,
        released: &Arc<AtomicBool>,
    ) -> TaskHandle {
        let (held, released) = (Arc::clone(held), Arc::clone(released));
        let Ok(handle) = scheduler.spawn_boxed(
            Band::Service,
            crate::fixed::TaskTraits::default(),
            Box::new(move |_: &TaskContext<'_>| hold_until(&held, &released)),
        ) else {
            panic!("posted");
        };
        handle
    }

    /// Whether the calling thread left its wait without reading its queues, without a flag up
    /// and without a bit posed, from `reads` reads before it.
    fn left_without_reading(scheduler: &Scheduler, me: &AttachedThread, reads: u32) {
        assert_eq!(
            frame_bits_reads(),
            reads,
            "no read of its queues at the end of the wait"
        );
        let Some(place) = me.id().map(|id| id.0) else {
            panic!("a participant");
        };
        assert!(!me.bits_left(), "the flag down");
        assert!(!posed(scheduler, Band::Frame, place), "no bit of a frame");
        assert!(!posed(scheduler, Band::Urgent, place), "no urgent bit");
    }

    /// A scheduler with one worker of service, which does not help the frame, and none of
    /// frame, on a machine of two cores, the probe off, and the calling thread attached as a
    /// participant: the thread alone takes the tasks of a frame, and never a task of service.
    fn alone_on_the_frame() -> (Scheduler, AttachedThread) {
        let mut config = SchedulerConfig::for_tests(0, 1);
        config.service_helps_frame = crate::participant::Choice::Off;
        let Ok(topology) = CpuTopology::given_one_level(2) else {
            panic!("no topology");
        };
        let Ok(scheduler) = Scheduler::start(&config, &topology) else {
            panic!("no scheduler");
        };
        let Ok(me) = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
        else {
            panic!("not attached");
        };
        (scheduler, me)
    }

    /// A task that posts a task of a frame in the own queue of the thread that runs it: the
    /// body of `leaves_a_task` and of `LEAVES`.
    fn leaves(ctx: &TaskContext<'_>, _: crate::fixed::TaskPayload) {
        if ctx
            .spawn_fixed(
                &crate::test_support::DOES_NOTHING,
                crate::fixed::TaskPayload::default(),
                Band::Frame,
            )
            .is_err()
        {
            LEFT_REFUSED.fetch_add(1, Ordering::AcqRel);
        }
    }

    static LEAVES: crate::fixed::TaskKind = crate::fixed::TaskKind {
        name: "test.leaves",
        run: leaves,
    };

    /// Raises the flag of a bit left of `me`, the only taker of the tasks of a frame: a pump of
    /// no budget runs a task that leaves another in its own queue.
    fn raise_the_flag(scheduler: &Scheduler, me: &mut AttachedThread) {
        let Ok(()) =
            scheduler.spawn_fixed(&LEAVES, crate::fixed::TaskPayload::default(), Band::Frame)
        else {
            panic!("posted");
        };
        let _ = me.pump(t3dd_base::NanoDuration(0));
        left_posted();
        assert!(me.bits_left(), "a task left in its own queue, the flag up");
    }

    /// A wait where the caller may block leaves after its last search found nothing and no
    /// task ran since, whatever the exit: refused because another
    /// thread already waits for the task, or the task seen finished at the top of its loop
    /// once a worker ended it while this thread slept. Neither reads its queues again, and
    /// both lower the flag of a bit left, raised before each. The tasks waited for are of the
    /// band of service, which the attached thread does not take while a worker of service
    /// exists.
    #[test]
    fn a_wait_that_ran_nothing_since_its_empty_search_reads_no_queue() {
        let (scheduler, mut me) = alone_on_the_frame();
        let Some(place) = me.id().map(|id| id.0) else {
            panic!("a participant");
        };
        // Refused: another attached thread waits for the task first, asleep in its wait. The
        // flag rises before that thread comes: it may take the task left, which changes
        // nothing, the search of this thread finding its queue empty all the same.
        let held = Arc::new(AtomicU64::new(0));
        let released = Arc::new(AtomicBool::new(false));
        let first = held_task(&scheduler, &held, &released);
        // Posed as soon as the task is held, before anything that may fail; moved into the scope
        // below, it falls before the scope joins the other thread, the test failing or not.
        let release = Lift::releasing(&released);
        raise_the_flag(&scheduler, &mut me);
        // No place until the other thread is attached: `asleep` finds none at `usize::MAX`.
        let other_place = AtomicUsize::new(usize::MAX);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let Ok(mut other) = scheduler.attach_current_thread(
                    AttachedRole::Participant("other"),
                    CoreOccupancy::Sleeping,
                ) else {
                    panic!("not attached");
                };
                let Some(at) = other.id().map(|id| id.0) else {
                    panic!("a participant");
                };
                other_place.store(at, Ordering::Release);
                assert_eq!(other.wait_task(first), Ok(WaitReport::Done));
            });
            wait_until(
                &|| held.load(Ordering::Acquire) != 0,
                "a worker holds the task",
            );
            wait_until(
                &|| asleep(&scheduler, other_place.load(Ordering::Acquire)),
                "the other thread waits for the task",
            );
            let reads = frame_bits_reads();
            assert_eq!(
                me.wait_task(first),
                Err(crate::participant::TaskError::WaitTaken)
            );
            left_without_reading(&scheduler, &me, reads);
            drop(release);
        });
        // Seen finished at the top of its loop: the task ends while this thread sleeps.
        let released = Arc::new(AtomicBool::new(false));
        let second = held_task(&scheduler, &held, &released);
        // Posed as soon as the task is held, before anything that may fail; moved into the scope
        // below, it falls before the scope joins the other thread.
        let release = Lift::releasing(&released);
        raise_the_flag(&scheduler, &mut me);
        std::thread::scope(|scope| {
            // It stops as soon as the guard let the task go, the test failing or not.
            scope.spawn(|| {
                // Lets the task go once the test thread sleeps, by a guard of its own, whatever
                // way the wait ends.
                let on_sleep = Lift::releasing(&released);
                wait_until(
                    &|| asleep(&scheduler, place) || released.load(Ordering::Acquire),
                    "the test thread sleeps",
                );
                drop(on_sleep);
            });
            let reads = frame_bits_reads();
            assert_eq!(me.wait_task(second), Ok(WaitReport::Done));
            left_without_reading(&scheduler, &me, reads);
            drop(release);
        });
    }
}
