//! Node 2 of the step, the reads of the boundary (`docs/design/frame.md` §3.7): parallel, after
//! node 1, before the systems. It holds the share of the storage of
//! its world from the binding, and passes the share itself to the reads, which see the state
//! after the writes of node 1, the one the systems will see; nothing writes while it runs. Its
//! plan is the count of the reads node 1 ranged, read by its key in the table of the reads: none,
//! and the node ends on the spot, without a task. A read not begun at the end of the budget of
//! the boundary (`BoundaryDeadline`, which node 1 writes) waits in the table for the next step.

use core::any::Any;
use core::ops::Range;
use std::sync::Arc;

use t3dd_base::Nanos;
use t3dd_command::{BoundaryReads, Registry, play_boundary_reads};
use t3dd_ecs::{ResourceKey, StorageBinding, StorageShare, World, WorldId};
use t3dd_tasks::{BindError, FrameTask, PlanInput, TaskContext, TaskFault, WorkPlan};

/// The deadline of the reads of the boundary of a track: the instant the budget of its boundary
/// ends, on the clock of the registry (`BoundaryReport::reads_deadline`), past which a read not
/// begun waits for the next step. A resource of the world of a track whose table of commands is
/// open (`STEP_RESOURCES`). Node 1 writes it once it ranged reads, or when reads a deadline
/// before left still wait, in a lot with or without a step; node 2 alone reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BoundaryDeadline {
    pub(super) at: Nanos,
}

impl BoundaryDeadline {
    /// The instant the budget of the boundary that wrote it ends.
    pub fn at(&self) -> Nanos {
        self.at
    }
}

/// The keys of the reads of the boundary in the frozen types of a world, found at the assembly:
/// the table of the reads and their deadline.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ReadsKeys {
    pub(crate) reads: ResourceKey,
    pub(crate) deadline: ResourceKey,
}

impl ReadsKeys {
    /// The two keys, when the world declares both.
    pub(crate) fn of(types: &t3dd_ecs::FrozenTypes) -> Option<Self> {
        let resources = types.resources();
        Some(Self {
            reads: resources.key_of::<BoundaryReads>()?,
            deadline: resources.key_of::<BoundaryDeadline>()?,
        })
    }

    /// The reads that wait in the table of `world`, out of a step: 0 without the table.
    #[inline]
    pub(crate) fn waiting(self, world: &World) -> u32 {
        world
            .resource_at::<BoundaryReads>(self.reads)
            .map_or(0, |reads| reads.pending_len())
    }
}

/// Node 2 of the graph of a step of the world `world`.
pub(crate) struct BoundaryReadsNode {
    pub(crate) registry: Arc<Registry>,
    pub(crate) world: WorldId,
    /// The keys of the table of the reads and of their deadline in the frozen types of the
    /// world, found at the assembly.
    pub(crate) keys: ReadsKeys,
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
                .resource_read_at::<BoundaryReads>(self.keys.reads)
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
        let Some(share) = self.share.as_ref() else {
            return Ok(());
        };
        // Written by node 1 whenever reads wait: a world without it ranged none.
        let Ok(deadline) = share.resource_read_at::<BoundaryDeadline>(self.keys.deadline) else {
            return Ok(());
        };
        let deadline = deadline.at;
        play_boundary_reads(&self.registry, share, blocks, deadline);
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
