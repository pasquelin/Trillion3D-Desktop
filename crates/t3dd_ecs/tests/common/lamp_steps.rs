//! The trial the walks of switches share (`first_read_walk`, `switch_walk`): its entities, which of
//! them hold a lamp and a flag, and its steps of four nodes: written once.

use t3dd_ecs::change::{VersionRange, WorldVersion};
use t3dd_ecs::{EcsError, World};

/// The nodes of the steps of the trial.
pub const NODES: u32 = 4;

/// The entities made before the first step.
pub const ENTITIES: u32 = 600;

/// One rank in this many holds no lamp.
pub const WITHOUT_LAMP: u32 = 5;

/// One rank in this many holds a flag, switched off at its birth.
pub const WITH_FLAG: u32 = 3;

/// The base of the first step of the trial.
pub const FIRST_STEP: u64 = 10;

/// The steps run before the one measured, so that every buffer has its room.
pub const WARM_STEPS: usize = 40;

/// The versions of the step of base `base`.
pub fn steps(base: u64) -> VersionRange {
    t3dd_ecs::test_support::step_versions(base, u64::from(NODES))
}

/// The version of the node of rank `rank` of the step of base `base`.
pub fn node(base: u64, rank: u64) -> WorldVersion {
    WorldVersion(base + rank)
}

/// Opens the step of base `base`, then enters its first node.
pub fn open(world: &mut World, base: u64) -> Result<(), EcsError> {
    world.open_step(steps(base), crate::track::next(world))?;
    world.enter_node(node(base, 1))
}

/// Whether the rank `rank` holds a lamp.
pub fn has_lamp(rank: u32) -> bool {
    !rank.is_multiple_of(WITHOUT_LAMP)
}
