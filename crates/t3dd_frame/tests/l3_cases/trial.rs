//! What the cases of frame-L3 share: the types and systems of the tests, worlds that declare
//! the resources of the step, and tracks whose graph of steps is the template's.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use t3dd_base::{Rate, TrackId};
use t3dd_ecs::{
    Component, ComponentSet, EcsError, EcsFacts, EcsRules, TypeRegistry, World, WorldId,
    component_set, system,
};
use t3dd_frame::clock::{SimClock, StepMode};
use t3dd_frame::conductor::TrackGraphs;
use t3dd_frame::step::{STEP_RESOURCES, StepGraph, StepSystem, StepTemplate, StepVariant};
use t3dd_reflect::Reflect;
use t3dd_tasks::BoundGraph;

use crate::l2_common::{Rig, idle_service, locked, spec};

/// A value the systems of the tests write.
#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "trial.mark")]
pub struct Mark {
    /// The value.
    pub value: u64,
}

/// The types of the tests.
pub static TRIAL: ComponentSet = component_set!(trial: Mark);

/// What the exclusive systems of the tests saw: their world, their name, the step.
pub static TRACE: Mutex<Vec<(WorldId, &'static str, u64)>> = Mutex::new(Vec::new());

/// The worlds whose `trial.breaker` fails at its next run.
pub static BREAK: Mutex<Vec<WorldId>> = Mutex::new(Vec::new());

/// Set once a step of a world that breaks has run its breaker.
pub static BROKE: AtomicBool = AtomicBool::new(false);

/// Writes the system `name` and the step of its world in the trace.
fn trace(world: &World, name: &'static str) -> Result<(), EcsError> {
    let tick = world.resource::<SimClock>()?.tick.0;
    locked(&TRACE).push((world.id(), name, tick));
    Ok(())
}

/// The steps the system `name` ran at in `world`, in their order.
pub fn ran(world: WorldId, name: &str) -> Vec<u64> {
    locked(&TRACE)
        .iter()
        .filter(|(of, system, _)| *of == world && *system == name)
        .map(|(_, _, tick)| *tick)
        .collect()
}

/// The systems that ran in `world`, in their order.
pub fn order(world: WorldId) -> Vec<&'static str> {
    locked(&TRACE)
        .iter()
        .filter(|(of, _, _)| *of == world)
        .map(|(_, system, _)| *system)
        .collect()
}

/// Runs after `trial.second`, although declared before it.
#[system(module = "trial", exclusive, after = "trial.second")]
pub fn first(world: &mut World) -> Result<(), EcsError> {
    trace(world, "trial.first")
}

/// The first of the simulation.
#[system(module = "trial", exclusive)]
pub fn second(world: &mut World) -> Result<(), EcsError> {
    trace(world, "trial.second")
}

/// A reaction.
#[system(module = "trial", exclusive, phase = "react")]
pub fn third(world: &mut World) -> Result<(), EcsError> {
    trace(world, "trial.third")
}

/// A system that sends: the phase `send`.
#[system(module = "trial", exclusive, phase = "send")]
pub fn sender(world: &mut World) -> Result<(), EcsError> {
    trace(world, "trial.sender")
}

/// A system of a phase the step does not have.
#[system(module = "trial", exclusive, phase = "elsewhere")]
pub fn stray(world: &mut World) -> Result<(), EcsError> {
    trace(world, "trial.stray")
}

/// Fails in a world `BREAK` names; runs otherwise.
#[system(module = "trial", exclusive)]
pub fn breaker(world: &mut World) -> Result<(), EcsError> {
    trace(world, "trial.breaker")?;
    if locked(&BREAK).contains(&world.id()) {
        BROKE.store(true, Ordering::Release);
        return Err(EcsError::Full);
    }
    Ok(())
}

/// A system of the core of the engine: no flag of presence.
pub fn core(decl: &'static t3dd_ecs::SystemDecl) -> StepSystem {
    StepSystem {
        decl,
        presence: None,
    }
}

/// A world of the types of the tests that declares the resources of the step.
pub fn trial_world() -> World {
    let mut types = TypeRegistry::new();
    types.declare(&TRIAL);
    types.declare_resources(&STEP_RESOURCES);
    let types = match types.freeze() {
        Ok(types) => types,
        Err(error) => panic!("the types freeze: {error}"),
    };
    let rules = EcsRules::with_rules(EcsFacts {
        l1d_bytes: Some(128 * 1024),
        page_bytes: 4 * 1024,
        allowed_bytes: 16 << 30,
        returns_to_system: true,
        memory_budget_bytes: 8 << 30,
        max_backlog_ticks: 16,
        step_nanos: 8_333_333,
    });
    match World::new(&types, &rules) {
        Ok(world) => world,
        Err(error) => panic!("a world: {error}"),
    }
}

/// The graph of the steps of `world` with `systems`, in `variant`.
pub fn assemble(world: &World, systems: &[StepSystem], variant: StepVariant) -> StepGraph {
    match StepTemplate::new(variant).assemble(world, systems) {
        Ok(graph) => graph,
        Err(error) => panic!("the step is assembled: {error}"),
    }
}

/// The graph of the steps of `world` with `systems`, from `template`, compiled and bound.
pub fn bound_step(
    rig: &Rig,
    world: &mut World,
    template: StepTemplate,
    systems: &[StepSystem],
) -> BoundGraph {
    let graph = match template.assemble(world, systems) {
        Ok(graph) => graph,
        Err(error) => panic!("the step is assembled: {error}"),
    };
    let compiled = match graph.compile(&rig.scheduler, None) {
        Ok(compiled) => compiled,
        Err(error) => panic!("the step compiles: {error}"),
    };
    match compiled.bind(world) {
        Ok(bound) => bound,
        Err(refused) => panic!("the step is bound: {}", refused.error),
    }
}

/// Adds a track `name` at 120 steps a second, paused or not, whose steps are the template's
/// with `systems`, and whose service does nothing; its world's identity.
pub fn add_track(
    rig: &mut Rig,
    name: &str,
    systems: &[StepSystem],
    paused: bool,
) -> (TrackId, WorldId) {
    let service = idle_service(&rig.scheduler);
    add_served_track(rig, name, systems, paused, service)
}

/// Adds a track as `add_track` does, whose graph of service is `service`.
pub fn add_served_track(
    rig: &mut Rig,
    name: &str,
    systems: &[StepSystem],
    paused: bool,
    service: BoundGraph,
) -> (TrackId, WorldId) {
    add_track_of(
        rig,
        name,
        StepTemplate::ordinary(),
        systems,
        paused,
        service,
    )
}

/// Adds a track as `add_served_track` does, whose steps are those of `template`.
pub fn add_track_of(
    rig: &mut Rig,
    name: &str,
    template: StepTemplate,
    systems: &[StepSystem],
    paused: bool,
    service: BoundGraph,
) -> (TrackId, WorldId) {
    let mut world = trial_world();
    let id = world.id();
    let step = bound_step(rig, &mut world, template, systems);
    let graphs = TrackGraphs {
        step,
        service,
        more: Vec::new(),
    };
    let spec = spec(name, Rate::whole(120), StepMode::Fixed, paused);
    match rig.conductor.add_track(&rig.scheduler, spec, world, graphs) {
        Ok(track) => (track, id),
        Err(error) => panic!("the track was not added: {error}"),
    }
}
