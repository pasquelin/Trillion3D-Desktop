//! What the scheduler offers for the graphs (§4): reserve a slot, compile, install, register
//! a port, signal a milestone, read the nodes of a graph, list and resume the systems
//! suspended after a panic; and the child of a node, counted in it.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::ModuleName;

use super::GraphTask;
use super::body::NodeTask;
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

/// What a node of a graph installed is, for `task.graph.get` (lot L5).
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
    /// The cost learnt per row, in nanoseconds; 0: not learnt.
    pub cost_per_row_ns: f64,
    /// The batches past their budget, and the longest, in nanoseconds.
    pub overruns: u32,
    /// See `overruns`.
    pub longest_ns: u64,
    /// Whether it is suspended after a panic.
    pub suspended: bool,
}

impl Scheduler {
    /// Time 1 (§3.7): compiles `spec`, off the frame and without the world. The same spec
    /// always gives the same graph.
    ///
    /// # Errors
    ///
    /// `task.graph_cycle`, `task.graph_band_inversion`, `task.graph_exclusive_unordered`,
    /// `task.graph_unknown_node`, `task.graph_too_large`,
    /// `task.gpu_variant_on_deterministic_node`.
    pub fn compile_graph(&self, spec: GraphSpec) -> Result<CompiledGraph, GraphError> {
        compile(spec)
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
            })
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
    /// `task.unknown_graph` (not a milestone of the graph installed); `task.queue_full`.
    pub fn signal_milestone(&self, milestone: MilestoneRef) -> Result<(), GraphError> {
        let shared = &self.shared;
        let state = shared.graphs.reserved(milestone.slot)?;
        let band = state
            .body
            .try_borrow()
            .ok()
            .and_then(|body| {
                body.as_ref().and_then(|body| {
                    body.nodes
                        .get(milestone.node.0 as usize)
                        .filter(|node| matches!(node.task, NodeTask::Milestone))
                        .map(|node| node.band)
                })
            })
            .ok_or(GraphError::UnknownGraph)?;
        let word = TaskRef::graph(GraphTask::Node {
            slot: milestone.slot.index,
            node: milestone.node.0,
            start: 0,
            end: 0,
        });
        match post_ref(shared, word, band, Poster::Outside, true) {
            Route::Queued | Route::RunNow => Ok(()),
            Route::Refused => Err(GraphError::Task(TaskError::QueueFull)),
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
                let rank = u32::try_from(rank).unwrap_or(u32::MAX);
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
                    cost_per_row_ns: f64::from_bits(state.cost_per_row.load(Ordering::Relaxed)),
                    overruns: state.overruns.load(Ordering::Relaxed),
                    longest_ns: state.longest_ns.load(Ordering::Relaxed),
                    suspended: state.suspended.load(Ordering::Acquire),
                }
            })
            .collect())
    }

    /// The systems suspended after a panic (§3.24 point 1), in every graph installed. Off
    /// the frame: it allocates.
    pub fn suspended_systems(&self) -> Vec<SuspendedSystem> {
        let mut found = Vec::new();
        self.shared.graphs.each_slot(|index, state| {
            let Ok(body) = state.body.try_borrow() else {
                return;
            };
            let Some(body) = body.as_ref() else {
                return;
            };
            let slot = GraphSlot {
                index,
                generation: state.reservation.load(Ordering::Acquire),
            };
            for (rank, (node, node_state)) in body.nodes.iter().zip(body.state.iter()).enumerate() {
                if node_state.suspended.load(Ordering::Acquire) {
                    found.push(SuspendedSystem {
                        slot,
                        node: NodeRank(u32::try_from(rank).unwrap_or(u32::MAX)),
                        name: node.name,
                        module: node.module,
                        step: node_state.suspended_step.load(Ordering::Relaxed),
                    });
                }
            }
        });
        found
    }

    /// Resumes a system suspended after a panic: it runs again from the next step.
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
        if node_state.suspended.swap(false, Ordering::AcqRel) {
            Ok(())
        } else {
            Err(GraphError::SystemNotSuspended)
        }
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
    let word = TaskRef::graph(GraphTask::Child {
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
            // Every queue full: run here; the batch that posted it still holds its units, so
            // this never ends the node.
            run_pooled(shared, ctx.participant, ctx.band, ctx.scratch, posted.slot);
            units.fetch_sub(1, Ordering::AcqRel);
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

    use crate::graph::{
        ExclusiveOutcome, ExclusiveTask, GraphSpec, NodeKind, NodeSpec, RunInput, TaskFault,
        VersionBase,
    };
    use crate::participant::{
        AttachedRole, Count, Scheduler, SchedulerConfig, TaskContext, WaitReport, given_machine,
    };
    use crate::queue::Band;
    use crate::threads::{CoreOccupancy, NoThreads};

    /// An exclusive node that finishes.
    struct Finishes;

    impl ExclusiveTask for Finishes {
        fn run(
            &self,
            _: &TaskContext<'_>,
            _: &mut dyn RunInput,
        ) -> Result<ExclusiveOutcome, TaskFault> {
            Ok(ExclusiveOutcome::Finish)
        }
    }

    /// The count of the shared ownership of a graph does not move in steady state: a
    /// thousand runs without an installation leave it where the first one put it (one clone
    /// in the cache of the participant).
    #[test]
    fn graph_count_steady() {
        let mut config = SchedulerConfig::default();
        config.throttle.probe = false;
        config.frame_workers = Count::Set(0);
        config.service_workers = Count::Set(0);
        let Ok(topology) = given_machine(&[("Performance", 1)]) else {
            panic!("no topology");
        };
        let Ok(scheduler) = Scheduler::start_with(&config, &topology, Box::new(NoThreads)) else {
            panic!("no scheduler");
        };
        let Ok(mut me) = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
        else {
            panic!("not attached");
        };
        let spec = GraphSpec {
            nodes: vec![NodeSpec::new(
                "finishes",
                t3dd_base::ModuleName("test"),
                NodeKind::Exclusive(Box::new(Finishes)),
            )],
        };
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
            assert_eq!(me.wait(ticket), Ok(WaitReport::Done));
        };
        run();
        let after_first = count();
        assert_eq!(after_first, 2, "the slot, and the cache of the participant");
        for _ in 0..1_000 {
            run();
        }
        assert_eq!(count(), after_first);
    }
}
