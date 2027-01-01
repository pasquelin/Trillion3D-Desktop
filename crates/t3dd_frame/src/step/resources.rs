//! The resources the graph of a step writes in the world of its track (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md`
//! §3.7, §3.16): the clock of the step, written by node 1 at the opening of each step,
//! the state of the families of systems, written by node 1 before the systems run, the values
//! of steps a replay gives, which node 1 applies at their steps, and the
//! commands the graph plays, placed when it is bound, and the deadline of the reads of the
//! boundary, placed when the table of the commands opens, and the systems of the graph,
//! placed when it is bound. A world
//! a track plays declares them (`TypeRegistry::declare_resources(&STEP_RESOURCES)`); a world
//! that does not has no clock to read and no family to gate.

use t3dd_ecs::{Resource, ResourceDecl, ResourceSet};
use t3dd_reflect::{TypeDesc, ValueKind};

use super::FRAME_MODULE;
use super::reads::BoundaryDeadline;
use super::state::BoundaryCommands;
use crate::clock::SimClock;
use crate::commands::StepSystems;
use crate::family::FamilySteps;
use crate::track::ReplayedValues;

/// Fixed (format): the description of the clock of the step as a resource.
static SIM_CLOCK_DESC: TypeDesc = TypeDesc::opaque(
    core::any::TypeId::of::<SimClock>(),
    "frame.sim_clock",
    ValueKind::Composite,
    None,
);

/// Fixed (format): the description of the state of the families as a resource.
static FAMILY_STEPS_DESC: TypeDesc = TypeDesc::opaque(
    core::any::TypeId::of::<FamilySteps>(),
    "frame.family_steps",
    ValueKind::Composite,
    None,
);

/// Fixed (format): the description of the commands a graph of steps plays, as a resource.
static BOUNDARY_COMMANDS_DESC: TypeDesc = TypeDesc::opaque(
    core::any::TypeId::of::<BoundaryCommands>(),
    "frame.boundary_commands",
    ValueKind::Composite,
    None,
);

/// Fixed (format): the description of the deadline of the reads of the boundary as a resource.
static BOUNDARY_DEADLINE_DESC: TypeDesc = TypeDesc::opaque(
    core::any::TypeId::of::<BoundaryDeadline>(),
    "frame.boundary_deadline",
    ValueKind::Composite,
    None,
);

/// Fixed (format): the description of the values of steps a replay gives, as a resource.
static REPLAYED_VALUES_DESC: TypeDesc = TypeDesc::opaque(
    core::any::TypeId::of::<ReplayedValues>(),
    "frame.replayed_values",
    ValueKind::Composite,
    None,
);

/// Fixed (format): the description of the systems of the graphs of a track, as a resource.
static STEP_SYSTEMS_DESC: TypeDesc = TypeDesc::opaque(
    core::any::TypeId::of::<StepSystems>(),
    "frame.step_systems",
    ValueKind::Composite,
    None,
);

/// The systems of the graphs bound to the world and those switched off: placed at the binding,
/// written by a switch at the boundary, never in a step.
impl Resource for StepSystems {
    const DECL: &'static ResourceDecl =
        &ResourceDecl::opaque::<Self>(&STEP_SYSTEMS_DESC).of_each_world();
}

/// The values of steps a replay gives: node 1 applies them at the boundary of their step, in
/// place of computing them, and drops them; they take no place in the dated queue. No shipped
/// code fills them yet (spec 343, precision 10); never a write of the game.
impl Resource for ReplayedValues {
    const DECL: &'static ResourceDecl = &ResourceDecl::opaque::<Self>(&REPLAYED_VALUES_DESC)
        .every_step()
        .of_each_world();
}

/// The deadline of the reads of the boundary: written by node 1 when reads wait, read by node 2,
/// never a write of the game.
impl Resource for BoundaryDeadline {
    const DECL: &'static ResourceDecl = &ResourceDecl::opaque::<Self>(&BOUNDARY_DEADLINE_DESC)
        .every_step()
        .of_each_world();
}

/// The commands the graph of steps bound to the world plays: placed at the binding, read when
/// the boundary opens, never in a step.
impl Resource for BoundaryCommands {
    const DECL: &'static ResourceDecl =
        &ResourceDecl::opaque::<Self>(&BOUNDARY_COMMANDS_DESC).of_each_world();
}

/// The clock of the step: it changes at each step, its readers run at each step, and it is
/// never a write of the game in the step's write summary.
impl Resource for SimClock {
    const DECL: &'static ResourceDecl = &ResourceDecl::opaque::<Self>(&SIM_CLOCK_DESC)
        .every_step()
        .of_each_world();
}

/// The gates and quotas of the families: written by node 1 at each step, read by the plans of
/// their systems, never a write of the game.
impl Resource for FamilySteps {
    const DECL: &'static ResourceDecl = &ResourceDecl::opaque::<Self>(&FAMILY_STEPS_DESC)
        .every_step()
        .of_each_world();
}

/// The resources of the graph of a step, declared by the host for each world a track plays.
pub static STEP_RESOURCES: ResourceSet = ResourceSet {
    module: FRAME_MODULE.0,
    resources: &[
        <SimClock as Resource>::DECL,
        <FamilySteps as Resource>::DECL,
        <BoundaryCommands as Resource>::DECL,
        <BoundaryDeadline as Resource>::DECL,
        <ReplayedValues as Resource>::DECL,
        <StepSystems as Resource>::DECL,
        #[cfg(feature = "rollback")]
        <crate::resim::ReplayGraphs as Resource>::DECL,
        #[cfg(feature = "rollback")]
        <crate::effects::EffectBook as Resource>::DECL,
    ],
    events: &[],
};
