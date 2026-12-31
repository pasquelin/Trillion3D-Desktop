//! The graph of a step (§3.7, §3.8, §3.18, §3.20, §3.22 to §3.24; lot L3): compiled once off
//! the frame, bound in the lot of service, installed between two runs, run without
//! allocation — exclusive nodes that receive the input in `&mut`, parallel nodes cut in
//! ranges of blocks on demand, steps re-armed on the same worker, an early end, a base of
//! versions, nodes of an absent module that plan nothing, a GPU version declared and never
//! chosen in P1, and a panic in a system caught at the frontier of its batch.

mod api;
mod body;
mod compile;
mod config;
mod error;
mod resume;
mod run;
mod spec;
mod table;

#[cfg(test)]
mod model;
#[cfg(test)]
mod model_close;
#[cfg(test)]
mod model_milestone;
#[cfg(test)]
mod model_resume;
#[cfg(test)]
mod model_retire;

pub use api::{GraphCompiler, InstallRefused, NodeActivity, NodeReading};
pub use compile::{BindRefused, BoundGraph, CompiledGraph, MOST_NODES};
pub use config::{GraphConfig, MOST_GRAPHS, PanicPolicy};
pub use error::{GraphError, codes};
pub use run::{
    CompletionPort, MOST_BLOCKS, MOST_ROWS, MilestoneRef, NodeId, RunOutcome, RunRefused,
    RunReport, RunTicket, SuspendedSystem, VersionBase,
};
pub use spec::{
    AccessKey, AccessSet, BindError, Determinism, ExclusiveOutcome, ExclusiveTask, FrameTask,
    GpuVariantId, GraphSpec, ModulePresence, NodeKind, NodeOrigin, NodeSpec, OrderConstraint,
    PlanInput, RunInput, TaskFault, WorkPlan,
};
pub use table::{GraphSlot, PortId, SuspensionMark};

pub(crate) use api::{NodeOfTask, spawn_child};
pub(crate) use body::{NodeState, mark_as_range, mark_of_range};
pub(crate) use run::{
    RunStart, orphaned, ready_zone_sites, run_closed, run_done, run_failed, run_task, start,
    start_after, wait_for_run,
};
pub(crate) use spec::NoInput;
pub(crate) use table::{GraphCache, GraphRuntime, run_retirement};

/// A task of a graph, as its reference carries it (§3.5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum GraphWork {
    /// Blocks `start..end` of node `node` of graph `slot`; `start == end`: the whole node.
    Node {
        /// The slot of the graph.
        slot: u32,
        /// The node, by its rank.
        node: u32,
        /// The first block.
        start: u32,
        /// One past the last block.
        end: u32,
    },
    /// The successors `start..end` of node `node` of graph `slot`, in the order of its list,
    /// to release and plan.
    Release {
        /// The slot of the graph.
        slot: u32,
        /// The node whose successors these are.
        node: u32,
        /// The first successor in its list.
        start: u32,
        /// One past the last.
        end: u32,
    },
    /// A child of node `node` of graph `slot`, in slot `pooled` of the reserve.
    Child {
        /// The slot of the graph.
        slot: u32,
        /// The node it is counted in.
        node: u32,
        /// Its slot in the reserve.
        pooled: u32,
    },
}

impl GraphWork {
    /// The slot of its graph.
    #[inline]
    pub(crate) fn slot(self) -> u32 {
        match self {
            Self::Node { slot, .. } | Self::Release { slot, .. } | Self::Child { slot, .. } => slot,
        }
    }
}
