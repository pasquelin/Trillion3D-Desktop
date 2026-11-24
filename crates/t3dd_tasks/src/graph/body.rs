//! The body of a compiled graph (§3.7): its nodes in the order of their ranks, flat arrays of
//! successors, and the counters of each node on its own line, set back to their starting
//! value by each node as it ends. Made by the compilation, off the frame; shared by the slot
//! it is installed in and by the cache of each participant that runs it.

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};

use t3dd_alloc::CacheAligned;
use t3dd_base::ModuleName;

use super::spec::NodeOrigin;
use super::spec::{AccessSet, Determinism, ExclusiveTask, FrameTask, GpuVariantId, ModulePresence};
use crate::queue::Band;

/// What a node runs.
pub(crate) enum NodeTask {
    /// A parallel node.
    Parallel(Box<dyn FrameTask>),
    /// An exclusive node.
    Exclusive(Box<dyn ExclusiveTask>),
    /// A milestone.
    Milestone,
}

/// A node, as compiled.
pub(crate) struct NodeBody {
    pub(crate) name: &'static str,
    pub(crate) module: ModuleName,
    pub(crate) band: Band,
    /// The place of the attached thread it is bound to.
    pub(crate) affinity: Option<usize>,
    pub(crate) access: AccessSet,
    pub(crate) task: NodeTask,
    pub(crate) presence: Option<ModulePresence>,
    pub(crate) origin: NodeOrigin,
    pub(crate) determinism: Determinism,
    pub(crate) gpu_variant: Option<GpuVariantId>,
    /// Its predecessors after the transitive reduction (a root counts the virtual source).
    pub(crate) preds: u32,
}

/// The units a milestone waits for: its being made ready and its signal.
pub(crate) const MILESTONE_UNITS: u32 = 2;

/// The word of a milestone waiting in the step of mark `mark` with `units` units left.
#[inline]
pub(crate) const fn milestone_word(mark: u32, units: u32) -> u64 {
    ((mark as u64) << 32) | units as u64
}

/// The mark of the step and the units left of a word of a milestone.
#[inline]
pub(crate) const fn milestone_parts(word: u64) -> (u32, u32) {
    ((word >> 32) as u32, word as u32)
}

/// What moves while a node runs: on its own line.
pub(crate) struct NodeState {
    /// The predecessors not ended yet in this step.
    pub(crate) preds_left: AtomicU32,
    /// The units of work left: blocks and children of a parallel node, 1 for an exclusive
    /// node, `MILESTONE_UNITS` for a milestone.
    pub(crate) units_left: AtomicU32,
    /// The blocks of a batch of this run.
    pub(crate) batch: AtomicU32,
    /// The blocks and rows of this run, as its plan gave them (`u32::MAX`: rows unknown).
    pub(crate) blocks: AtomicU32,
    pub(crate) rows: AtomicU32,
    /// A batch panicked in this step: the batches not begun are not taken.
    pub(crate) panicked: AtomicBool,
    /// Suspended after a panic (§3.24): its plan is nothing until it is resumed.
    pub(crate) suspended: AtomicBool,
    /// The mark of the step it panicked at, given by the owner of the input.
    pub(crate) suspended_step: AtomicU64,
    /// The cost learnt per row, in nanoseconds, as the bits of an `f64`; 0: not learnt.
    pub(crate) cost_per_row: AtomicU64,
    /// The batches that went past the budget of a batch, and the longest one.
    pub(crate) overruns: AtomicU32,
    pub(crate) longest_ns: AtomicU64,
    /// The batches run in this run.
    pub(crate) batches: AtomicU32,
    /// The overruns of this run, for its report; `overruns` keeps the total.
    pub(crate) overruns_run: AtomicU32,
    /// The blocks of this run no batch has begun: a slow helper leaves the last ones to the
    /// fast family (amendment 5 point 8).
    pub(crate) unclaimed: AtomicU32,
    /// What an exclusive node gave, applied at its last unit, once its children ended
    /// (amendment 14 point 6): `OUTCOME_*`.
    pub(crate) outcome: AtomicU8,
    /// A milestone was signalled in this step: one signal per step (amendment 14 point 7).
    pub(crate) signalled: AtomicBool,
    /// A milestone: the mark of the step it waits in (high half) and its units left (low
    /// half), moved together, so that a signal of a step gone never counts (amendment 16
    /// point 2).
    pub(crate) milestone: AtomicU64,
    /// The node below it on the stack of the nodes ended whose successors wait to be released,
    /// by the one participant that ended it: the stack lives in the nodes, reserved by the
    /// compilation, and never grows (§3.7, point 2).
    pub(crate) below: AtomicU32,
}

/// What an exclusive node gave (`ExclusiveOutcome`), kept in its state.
pub(crate) const OUTCOME_CONTINUE: u8 = 0;
/// `RepeatStep`.
pub(crate) const OUTCOME_REPEAT: u8 = 1;
/// `Finish`.
pub(crate) const OUTCOME_FINISH: u8 = 2;
/// `EndRun`.
pub(crate) const OUTCOME_END: u8 = 3;

impl NodeState {
    fn new(preds: u32, units: u32) -> Self {
        Self {
            preds_left: AtomicU32::new(preds),
            units_left: AtomicU32::new(units),
            batch: AtomicU32::new(1),
            blocks: AtomicU32::new(0),
            rows: AtomicU32::new(u32::MAX),
            panicked: AtomicBool::new(false),
            suspended: AtomicBool::new(false),
            suspended_step: AtomicU64::new(0),
            cost_per_row: AtomicU64::new(0),
            overruns: AtomicU32::new(0),
            longest_ns: AtomicU64::new(0),
            batches: AtomicU32::new(0),
            overruns_run: AtomicU32::new(0),
            unclaimed: AtomicU32::new(0),
            outcome: AtomicU8::new(OUTCOME_CONTINUE),
            signalled: AtomicBool::new(false),
            milestone: AtomicU64::new(milestone_word(0, MILESTONE_UNITS)),
            below: AtomicU32::new(u32::MAX),
        }
    }

    /// Takes one unit of a milestone waiting in the step of mark `mark` — its readiness, or
    /// its signal: a unit of a step gone is dropped. Whether it took the last one.
    pub(crate) fn take_milestone_unit(&self, mark: u32) -> bool {
        let mut word = self.milestone.load(Ordering::Acquire);
        loop {
            let (at, units) = milestone_parts(word);
            if at != mark || units == 0 {
                return false;
            }
            match self.milestone.compare_exchange_weak(
                word,
                milestone_word(mark, units - 1),
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return units == 1,
                Err(now) => word = now,
            }
        }
    }
}

/// A compiled graph.
pub(crate) struct GraphBody {
    /// The nodes, by rank.
    pub(crate) nodes: Box<[NodeBody]>,
    /// Their counters, by rank.
    pub(crate) state: Box<[CacheAligned<NodeState>]>,
    /// Where the successors of each node start in `succs`; the last node is the virtual
    /// source, whose successors are the roots: `nodes.len() + 2` offsets.
    pub(crate) succ_start: Box<[u32]>,
    /// The successors, by rank, in the order of their ranks.
    pub(crate) succs: Box<[u32]>,
    /// The final node: the only sink, when it is exclusive.
    pub(crate) final_node: Option<u32>,
    /// The nodes bound to each attached thread, by (place, band): what its inbox keeps.
    pub(crate) bound: Box<[(usize, Band, u32)]>,
    /// The milestones, by rank: armed for its step by each start of a run.
    pub(crate) milestones: Box<[u32]>,
}

impl GraphBody {
    /// A body of `nodes` in rank order with their successors.
    pub(crate) fn new(
        nodes: Vec<NodeBody>,
        succ_start: Vec<u32>,
        succs: Vec<u32>,
        final_node: Option<u32>,
        bound: Vec<(usize, Band, u32)>,
    ) -> Self {
        let state = nodes
            .iter()
            .map(|node| CacheAligned(NodeState::new(node.preds, starting_units(&node.task))))
            .collect();
        let milestones = (0_u32..)
            .zip(nodes.iter())
            .filter(|(_, node)| matches!(node.task, NodeTask::Milestone))
            .map(|(rank, _)| rank)
            .collect();
        Self {
            nodes: nodes.into_boxed_slice(),
            state,
            succ_start: succ_start.into_boxed_slice(),
            succs: succs.into_boxed_slice(),
            final_node,
            bound: bound.into_boxed_slice(),
            milestones,
        }
    }

    /// The nodes.
    #[inline]
    pub(crate) fn len(&self) -> u32 {
        u32::try_from(self.nodes.len()).unwrap_or(u32::MAX)
    }

    /// The place of the virtual source in the lists of successors.
    #[inline]
    pub(crate) fn source(&self) -> u32 {
        self.len()
    }

    /// The successors of `node` (the virtual source included).
    #[inline]
    pub(crate) fn successors(&self, node: u32) -> &[u32] {
        let at = node as usize;
        let start = self.succ_start.get(at).copied().unwrap_or(0) as usize;
        let end = self.succ_start.get(at + 1).copied().unwrap_or(0) as usize;
        self.succs.get(start..end).unwrap_or(&[])
    }

    /// Sets the counters of `node` back to their starting value, for its next step.
    #[inline]
    pub(crate) fn reset(&self, node: u32) {
        if let (Some(body), Some(state)) =
            (self.nodes.get(node as usize), self.state.get(node as usize))
        {
            state.preds_left.store(body.preds, Ordering::Relaxed);
            state
                .units_left
                .store(starting_units(&body.task), Ordering::Relaxed);
            state.panicked.store(false, Ordering::Relaxed);
            state.outcome.store(OUTCOME_CONTINUE, Ordering::Relaxed);
            state.signalled.store(false, Ordering::Release);
        }
    }
}

/// The units a node waits for before it starts: a milestone, its readiness and its signal;
/// an exclusive node, its one run; a parallel node, set by its plan.
pub(crate) fn starting_units(task: &NodeTask) -> u32 {
    match task {
        NodeTask::Milestone => MILESTONE_UNITS,
        NodeTask::Exclusive(_) | NodeTask::Parallel(_) => 1,
    }
}
