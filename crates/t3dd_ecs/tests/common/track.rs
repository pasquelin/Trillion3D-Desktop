//! The track of the tests: the time it gives a world at each step it opens (`World::open_step`),
//! and a step of it played by hand.

use t3dd_base::{Rate, RateAnchor, TickIndex};
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::{EcsError, StepTime, World};

/// The rate of the track of the tests: that of the step of the facts of their machine
/// (`machine::facts`, 8 333 333 ns).
pub const RATE: Rate = Rate::whole(120);

/// The step `tick` of a track of fixed step whose instants come from `anchor`.
pub fn on(anchor: RateAnchor, tick: u64) -> StepTime {
    StepTime {
        tick: TickIndex(tick),
        anchor,
        variable_step: false,
    }
}

/// The step `tick` of a track of `RATE` born at step 0.
pub fn at(tick: u64) -> StepTime {
    on(RateAnchor::at_birth(RATE), tick)
}

/// The time of the next step of `world`, in a test that reads no deadline: numbered by the
/// first version past the boundary of the world, a number that only grows, as the step of a
/// track does.
pub fn next(world: &World) -> StepTime {
    at(world.version().0 + 1)
}

/// Opens the step `time` of the track of `world`, of one version past its boundary, no node in
/// it; the versions of the step.
pub fn open_only(world: &mut World, time: StepTime) -> Result<VersionRange, EcsError> {
    let start = world.version().0 + 1;
    let step = VersionRange {
        start: WorldVersion(start),
        end: WorldVersion(start + 1),
    };
    world.open_step(step, time)?;
    Ok(step)
}

/// The step `time` of the track of `world`, played by hand: opened at that time and closed, no
/// node in it. The systems run alone after it read that step.
pub fn track_step(world: &mut World, time: StepTime) -> Result<(), EcsError> {
    let step = open_only(world, time)?;
    world.written_in(step, &NodeSet::with_capacity(0));
    Ok(())
}
