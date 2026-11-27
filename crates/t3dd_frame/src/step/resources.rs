//! The resources the graph of a step writes in the world of its track (`docs/design/frame.md`
//! §3.7): the clock of the step, written by node 1 at the opening of each step. A world a
//! track plays declares them (`TypeRegistry::declare_resources(&STEP_RESOURCES)`); a world
//! that does not has no clock to read.

use t3dd_ecs::{Resource, ResourceDecl, ResourceSet};
use t3dd_reflect::{TypeDesc, ValueKind};

use crate::clock::SimClock;

/// Fixed (format): the description of the clock of the step as a resource.
static SIM_CLOCK_DESC: TypeDesc = TypeDesc::opaque("frame.sim_clock", ValueKind::Composite, None);

/// The clock of the step: it changes at each step, its readers run at each step, and it is
/// never a write of the game in the step's write summary.
impl Resource for SimClock {
    const DECL: &'static ResourceDecl = &ResourceDecl::opaque::<Self>(&SIM_CLOCK_DESC).every_step();
}

/// The resources of the graph of a step, declared by the host for each world a track plays.
pub static STEP_RESOURCES: ResourceSet = ResourceSet {
    module: "frame",
    resources: &[<SimClock as Resource>::DECL],
    events: &[],
};
