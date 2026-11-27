//! Node 2 of the step, the reads of the boundary (`docs/design/frame.md` §3.7, amendment 12
//! point 56): parallel, after node 1, before the systems. It holds the share of the storage of
//! its world from the binding, and passes the share itself to the reads, which see the state
//! after the writes of node 1, the one the systems will see; nothing writes while it runs. Its
//! plan is the count of the reads node 1 ranged, read by its key in the table of the reads: none,
//! and the node ends on the spot, without a task.

use core::any::Any;
use core::ops::Range;
use std::sync::Arc;

use t3dd_base::Nanos;
use t3dd_command::{BoundaryReads, Registry, play_boundary_reads};
use t3dd_ecs::{ResourceKey, StorageBinding, StorageShare, WorldId};
use t3dd_tasks::{BindError, FrameTask, PlanInput, TaskContext, TaskFault, WorkPlan};

/// Fixed (structure): the deadline of the reads of a step until the boundary gives the instant
/// its budget ends in the clock of the registry: a read begun is never cut, so without that
/// instant every read ranged is played.
const NO_DEADLINE: Nanos = Nanos(u64::MAX);

/// Node 2 of the graph of a step of the world `world`.
pub(crate) struct BoundaryReadsNode {
    pub(crate) registry: Arc<Registry>,
    pub(crate) world: WorldId,
    /// The key of the table of the reads in the frozen types of the world, found at the assembly.
    pub(crate) reads: ResourceKey,
    /// The share of the storage, taken at the binding.
    pub(crate) share: Option<StorageShare>,
}

impl BoundaryReadsNode {
    /// The reads ranged for this step: 0 without a share, or without the table (a boundary not
    /// opened).
    #[inline]
    fn pending(&self) -> u32 {
        self.share.as_ref().map_or(0, |share| {
            share
                .resource_read_at::<BoundaryReads>(self.reads)
                .map_or(0, |reads| reads.pending_len())
        })
    }
}

impl FrameTask for BoundaryReadsNode {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: self.pending(),
            rows: None,
        }
    }

    fn run(&self, _ctx: &TaskContext<'_>, blocks: Range<u32>) -> Result<(), TaskFault> {
        if let Some(share) = self.share.as_ref() {
            play_boundary_reads(&self.registry, share, blocks, NO_DEADLINE);
        }
        Ok(())
    }

    fn bind(&mut self, binding: &mut dyn Any) -> Result<(), BindError> {
        let wrong = BindError {
            code: t3dd_ecs::codes::BIND_WRONG_VALUE,
        };
        let binding = binding.downcast_mut::<StorageBinding>().ok_or(wrong)?;
        if binding.world() != self.world {
            return Err(wrong);
        }
        self.share = Some(binding.share());
        Ok(())
    }
}
