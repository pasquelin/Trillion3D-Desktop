//! Node 2 of the step, the reads of the boundary (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` §3.7): parallel, after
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
    /// The freeze of the types its keys were found in (`FrozenTypes::stamp`): a binding of a
    /// world whose types took new keys since is refused (`ecs.types_changed`).
    pub(crate) stamp: u64,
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
        play_boundary_reads(&self.registry, share, blocks, deadline.at());
        Ok(())
    }

    fn bind(&mut self, binding: &mut dyn Any) -> Result<(), BindError> {
        self.share = Some(StorageBinding::for_node(binding, self.world, self.stamp)?.share());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use t3dd_base::test_support::Outcome;

    use t3dd_ecs::{FrozenTypes, TypeRegistry, World};
    use t3dd_tasks::FrameTask;

    use super::{BoundaryReadsNode, ReadsKeys};
    use crate::step::STEP_RESOURCES;
    use crate::step::tests::{commands, facts};

    /// A freeze of the resources of the step alone: each call gives another freeze.
    fn step_types() -> Outcome<FrozenTypes> {
        let mut types = TypeRegistry::new();
        types.declare_resources(&STEP_RESOURCES);
        Ok(types.freeze()?)
    }

    /// Node 2 of `world`, built as the template builds it, on the types the world has now.
    fn node_on(world: &World) -> Outcome<BoundaryReadsNode> {
        let types = world.types();
        Ok(BoundaryReadsNode {
            registry: Arc::new(commands::test_commands(None)),
            world: world.id(),
            stamp: types.stamp(),
            keys: ReadsKeys::of(types).ok_or("the keys of the reads")?,
            share: None,
        })
    }

    /// Node 2 bound directly on a world whose types took new keys since it was built, without
    /// the preparation of the systems that would refuse before it: refused, no share taken
    /// (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md amendment 33); built on the types of the world, it binds. The
    /// half of node 9 is in the tests of the publication.
    #[test]
    fn frame_nodes_built_for_other_types_are_refused() -> Outcome {
        let mut world = World::new(&step_types()?, &facts::test_rules())?;
        let mut old = node_on(&world)?;
        world.rekey(&step_types()?)?;
        let mut binding = world.storage_binding()?;
        let refused = old.bind(&mut binding).err().map(|error| error.code);
        assert_eq!(refused, Some(t3dd_ecs::codes::TYPES_CHANGED));
        assert_eq!(world.status()?.storage_shares, 0);
        let mut new = node_on(&world)?;
        new.bind(&mut binding)
            .map_err(|error| format!("not bound: {}", error.code))?;
        assert_eq!(world.status()?.storage_shares, 1);
        Ok(())
    }
}
