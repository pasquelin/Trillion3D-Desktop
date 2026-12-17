//! The trial the walks of switches share (`first_read_walk`, `switch_walk`): its entities, which of
//! them hold a lamp and a flag, and its steps of four nodes: written once.

use t3dd_base::test_support::allocations_of;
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

/// From the base of a step to the next: its nodes, then the version of the boundary.
pub fn stride() -> u64 {
    u64::from(NODES) + 1
}

/// Plays `frame` on the steps of the trial from the first, `WARM_STEPS` of them so that every
/// buffer has its room, then once more, measured: what the step measured gave, and its
/// allocations.
pub fn warm_then_measured<S: Default>(
    world: &mut World,
    mut frame: impl FnMut(&mut World, u64) -> Result<S, EcsError>,
) -> Result<(S, u64), EcsError> {
    let mut base = FIRST_STEP;
    for _ in 0..WARM_STEPS {
        frame(world, base)?;
        base += stride();
    }
    let mut outcome = Ok(S::default());
    let allocations = allocations_of!(|| outcome = frame(world, base));
    Ok((outcome?, allocations))
}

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
