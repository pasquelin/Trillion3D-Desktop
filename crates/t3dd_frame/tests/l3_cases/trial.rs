//! What the cases of the step share: the types and systems of the tests, worlds that declare
//! the resources of the step, and tracks whose graph of steps is the template's.

use core::ops::Range;
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use t3dd_base::{NanoDuration, Nanos, Rate, TickIndex, TrackId};
use t3dd_command::{CallSource, Registry};
use t3dd_ecs::{
    Component, ComponentSet, EcsError, EcsRules, TypeRegistry, World, WorldId, component_set,
    system,
};
use t3dd_frame::clock::{SimClock, StepMode};
use t3dd_frame::conductor::TrackGraphs;
use t3dd_frame::service::ServiceTemplate;
use t3dd_frame::service::{MainSettings, ServiceGraph};
use t3dd_frame::step::{
    STEP_RESOURCES, StepGraph, StepSystem, StepTarget, StepTemplate, StepVariant,
};
use t3dd_reflect::Reflect;
use t3dd_settings::commands::SettingsService;
use t3dd_settings::test_support::name_key;
use t3dd_settings::{
    DeclIndex, PublishTarget, PublishedCopies, SettingSetDecl, SettingValue, SettingsEntry,
};
use t3dd_tasks::BoundGraph;

use super::commands::{SAVES_SOURCE, project_write};
use crate::l2_common::facts::{named_session_write, test_rules};
use crate::l2_common::settings::TrialSettings;
use crate::l2_common::{Rig, STEP_120, idle_service, locked, main_graph, spec, world_of};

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
static TRACE: Mutex<Vec<(WorldId, &'static str, u64)>> = Mutex::new(Vec::new());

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

/// While set, the step of `trial.holder` waits: its lot of steps stays in flight.
pub static HOLD: AtomicBool = AtomicBool::new(false);

/// Set when `trial.holder` began a step held.
pub static ENTERED: AtomicBool = AtomicBool::new(false);

/// Holds its step while `HOLD` is set.
#[system(module = "trial", exclusive)]
pub fn holder(_world: &mut World) -> Result<(), EcsError> {
    if HOLD.load(Ordering::Acquire) {
        ENTERED.store(true, Ordering::Release);
    }
    while HOLD.load(Ordering::Acquire) {
        std::thread::yield_now();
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
    trial_world_under(&test_rules())
}

/// The world of the trial systems, made for a cache of first level of `l1d_bytes`: what sizes
/// the blocks of its queries.
pub fn trial_world_with_l1d(l1d_bytes: u32) -> World {
    trial_world_under(&t3dd_ecs::test_support::test_rules_with_l1d(l1d_bytes))
}

/// The world of the trial systems under `rules`.
fn trial_world_under(rules: &EcsRules) -> World {
    let mut types = TypeRegistry::new();
    types.declare(&TRIAL);
    types.declare_resources(&STEP_RESOURCES);
    world_of(&types, rules)
}

/// The graph of the steps of `world` with `systems`, in `variant`.
pub fn assemble(world: &World, systems: &[StepSystem], variant: StepVariant) -> StepGraph {
    match StepTemplate::new(variant).assemble(&StepTarget::of(world), systems) {
        Ok(graph) => graph,
        Err(error) => panic!("the step is assembled: {error}"),
    }
}

/// The graph of the steps of `world` with `systems`, from `template`, compiled and bound.
fn bound_step(
    rig: &Rig,
    world: &mut World,
    template: StepTemplate,
    systems: &[StepSystem],
) -> BoundGraph {
    let graph = match template.assemble(&StepTarget::of(world), systems) {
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
    let service = idle(rig);
    add_served_track(rig, name, systems, paused, service)
}

/// Adds a track as `add_track` does, whose graph of service is `service`.
pub fn add_served_track(
    rig: &mut Rig,
    name: &str,
    systems: &[StepSystem],
    paused: bool,
    service: ServiceGraph,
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
    service: ServiceGraph,
) -> (TrackId, WorldId) {
    add_track_in(rig, name, template, systems, paused, service, trial_world())
}

/// Adds a track as `add_track_of` does, of the world `world`.
pub fn add_track_in(
    rig: &mut Rig,
    name: &str,
    template: StepTemplate,
    systems: &[StepSystem],
    paused: bool,
    service: ServiceGraph,
    mut world: World,
) -> (TrackId, WorldId) {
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

/// The graph of service of `template`, compiled and bound. A template the tests compile for no
/// world takes no share of the storage: it binds to a world of the tests that it leaves at once,
/// and serves any track after.
pub fn service_graph(rig: &Rig, template: ServiceTemplate) -> ServiceGraph {
    match template.bound(&rig.scheduler, &mut trial_world()) {
        Ok(graph) => graph,
        Err(error) => panic!("the graph of service: {error}"),
    }
}

/// Installs `copies` in the world of `track`, at home.
pub fn install_copies(rig: &mut Rig, track: TrackId, copies: PublishedCopies) {
    let lot = rig.home_lot(track);
    assert!(lot.world.install_settings(copies).is_ok());
}

/// The world of `track` is born `name` in the settings service `service`: its copies.
pub fn born_copies(service: &mut SettingsService, track: TrackId, name: &str) -> PublishedCopies {
    service
        .registry_mut()
        .track_born(track, Some(name_key(name)), None)
}

/// The world of `track`, at home, is born `name` in the settings service `service`: its copies
/// installed.
pub fn install_born(rig: &mut Rig, service: &mut SettingsService, track: TrackId, name: &str) {
    let copies = born_copies(service, track, name);
    install_copies(rig, track, copies);
}

/// The registry of settings of the tests, which puts the buffers of its versions in the
/// mailbox of a track at home, as the route of a lot of service would.
pub struct TestSettings(TrialSettings);

impl TestSettings {
    /// A registry of `sets`, each with the module that declares it.
    pub fn new(sets: &[(&'static str, &'static SettingSetDecl)]) -> Self {
        Self(TrialSettings::of(sets))
    }

    /// The world of `track`, at home, is born `name`: its copies installed.
    pub fn born(&mut self, rig: &mut Rig, track: TrackId, name: &str) {
        let copies = self.0.track_born(track, name);
        install_copies(rig, track, copies);
    }

    /// Writes `value` to `name` (with its address) in the session, and puts the buffer of
    /// `track` in its mailbox, dated at its next step.
    pub fn write(&mut self, rig: &mut Rig, track: TrackId, name: &str, value: SettingValue) {
        self.publish(rig, track, name, |_, _| named_session_write(name, value));
    }

    /// Writes `value` to `name` in the file of the project, swapped in, as `write` does.
    pub fn write_project(
        &mut self,
        rig: &mut Rig,
        track: TrackId,
        name: &str,
        value: SettingValue,
    ) {
        self.publish(rig, track, name, |index, made| {
            project_write(index, name, value, made)
        });
    }

    /// Applies `entry`, and puts the buffer of `track` in its mailbox, dated at its next step.
    fn publish(
        &mut self,
        rig: &mut Rig,
        track: TrackId,
        name: &str,
        make: impl FnOnce(&DeclIndex, u64) -> SettingsEntry,
    ) {
        let mut version = match self.0.apply_with(make) {
            Ok(version) => version,
            Err(replies) => panic!("a version for {name}: {replies}"),
        };
        let Some(delta) = version.take_delta(PublishTarget::Track(track)) else {
            panic!("a buffer for the track");
        };
        self.0.give_back_version(version);
        let at = rig
            .conductor
            .tracks()
            .get(track)
            .map_or(TickIndex(0), |sim| sim.clock.next_tick());
        assert!(rig.home_lot(track).mailbox.push(delta, at).is_ok());
    }
}

/// The idle graph of service of the tests, standing for a main one.
pub fn idle(rig: &Rig) -> ServiceGraph {
    main_graph(idle_service(&rig.scheduler))
}

/// What the main track's lots of service carry, for `service` and the commands of `commands`:
/// its global ring and what node S2 holds opened, its saves on the source it was made with.
pub fn main_settings(commands: &Registry, service: Box<SettingsService>) -> MainSettings {
    let (Some(global_record), Some(global)) =
        (commands.open_global_record(), commands.open_global())
    else {
        panic!("the global ring and the state of node S2 open");
    };
    MainSettings {
        service,
        global_record,
        global,
        saves: CallSource::interface(SAVES_SOURCE),
        fanout: None,
    }
}

/// Plays the steps `steps` of the tracks of `rig`, each at its instant from `start`.
pub fn play(rig: &mut Rig, start: Nanos, steps: Range<u64>) {
    for step in steps {
        rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
    }
}

/// The names of the nodes of `graph`, in their ranks.
pub fn node_names(graph: &t3dd_frame::step::StepGraph) -> Vec<&'static str> {
    graph.spec().nodes.iter().map(|node| node.name).collect()
}
