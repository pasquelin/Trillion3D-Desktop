//! The resources the graph of a step writes in the world of its track (`docs/design/frame.md`
//! §3.7, §3.16 point 9): the clock of the step, written by node 1 at the opening of each step,
//! and the state of the families of systems, written by node 1 before the systems run. A world
//! a track plays declares them (`TypeRegistry::declare_resources(&STEP_RESOURCES)`); a world
//! that does not has no clock to read and no family to gate.

use t3dd_ecs::{Resource, ResourceDecl, ResourceSet};
use t3dd_reflect::{TypeDesc, ValueKind};

use crate::clock::SimClock;
use crate::family::FamilySteps;
use crate::service::ServiceHooks;

/// Fixed (format): the description of the clock of the step as a resource.
static SIM_CLOCK_DESC: TypeDesc = TypeDesc::opaque("frame.sim_clock", ValueKind::Composite, None);

/// Fixed (format): the description of the state of the families as a resource.
static FAMILY_STEPS_DESC: TypeDesc =
    TypeDesc::opaque("frame.family_steps", ValueKind::Composite, None);

/// The clock of the step: it changes at each step, its readers run at each step, and it is
/// never a write of the game in the step's write summary.
impl Resource for SimClock {
    const DECL: &'static ResourceDecl = &ResourceDecl::opaque::<Self>(&SIM_CLOCK_DESC).every_step();
}

/// The gates and quotas of the families: written by node 1 at each step, read by the plans of
/// their systems, never a write of the game.
impl Resource for FamilySteps {
    const DECL: &'static ResourceDecl =
        &ResourceDecl::opaque::<Self>(&FAMILY_STEPS_DESC).every_step();
}

/// Fixed (format): the description of the hooks of the service lot as a resource.
static SERVICE_HOOKS_DESC: TypeDesc =
    TypeDesc::opaque("frame.service_hooks", ValueKind::Composite, None);

/// The hooks of the service lot of the main track, kept in its world.
impl Resource for ServiceHooks {
    const DECL: &'static ResourceDecl = &ResourceDecl::opaque::<Self>(&SERVICE_HOOKS_DESC);
}

/// The resources of the graph of a step, declared by the host for each world a track plays.
pub static STEP_RESOURCES: ResourceSet = ResourceSet {
    module: "frame",
    resources: &[
        <SimClock as Resource>::DECL,
        <FamilySteps as Resource>::DECL,
        <ServiceHooks as Resource>::DECL,
    ],
    events: &[],
};
