//! The time a track gives the world of a test at each step it opens (`World::open_step`): the
//! track of the tests never sleeps, so its step is numbered as the steps the world opened.

use t3dd_base::{Rate, RateAnchor, TickIndex};
use t3dd_ecs::{StepTime, World};

/// The rate of the track of the tests: that of the step of the facts of their machine
/// (`machine::facts`, 8 333 333 ns).
const RATE: Rate = Rate::whole(120);

/// The time of the next step of `world`, played by a track of `RATE` born at step 0.
pub fn next(world: &World) -> StepTime {
    StepTime {
        tick: TickIndex(world.steps_opened()),
        anchor: RateAnchor::at_birth(RATE),
    }
}
