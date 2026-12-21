//! The typed part of the bundle of a lot of service (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.8): a track born
//! at node S2 of the main track's lot, with its world, its copies, its table of commands and
//! player 0, its two graphs bound there and installed by the conductor on the return of the lot,
//! before its step 0, at the place reserved when the lot left; a refusal given back with the
//! bundle, its place free again; the graphs a facade compiled for a track that plays, bound by
//! S6 and installed between two of its lots; a track removed while the conductor runs
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 46), once its lot is home, its place free for a birth.

use std::sync::Arc;
use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT, held_while, until_within};

use t3dd_base::test_support::name_key;
use t3dd_base::{HostKind, HostProfile, HostSet, KnownModule, ModuleName, MonotonicClock};
use t3dd_base::{NanoDuration, PlayerId, Rate, TrackId};
use t3dd_command::{PlayerTable, Registry, Status};
use t3dd_ecs::settings::{EcsRelationSettings, RELATION_KEYS, RELATION_SETS, relation_keys};
use t3dd_ecs::test_support::type_key;
use t3dd_ecs::{
    AuthorityCheck, Component, ComponentSet, FrozenTypes, OnTargetDestroyed, ReflectedValues,
    TypeRegistry, WorldId, component_set,
};
use t3dd_frame::clock::{ClockMode, StepMode};
use t3dd_frame::commands::{FRAME_SET, FramePauseCommand, FrameStepCommand};
use t3dd_frame::conductor::{
    FrameSettings, ServiceBundle, ServiceDemand, ServiceSource, TrackRemoval,
    codes as conductor_codes,
};
use t3dd_frame::service::{CompiledTrackGraphs, ServiceTemplate, TrackBirth, codes};
use t3dd_frame::settings::FrameTimeSettings;
use t3dd_frame::step::{StepGraph, StepSystem, StepTarget, StepTemplate};
use t3dd_frame::track::FrameError;
use t3dd_reflect::Reflect;
use t3dd_settings::{SettingSetDecl, SettingType, SettingValue, SettingsBuilder, SettingsRegistry};

use super::boundary::AWAKE;
use super::commands::test_settings_service;
use super::home_settings::home_settings;
use super::tally::calls::AddDigitCommand;
use super::tally::{
    TALLY_READER, TallyBoundarySettings, TallyPlaySettings, tally_commands_on, tally_registry,
};
use super::trial::{
    ENTERED, HOLD, HOLDER, SECOND, add_served_track, add_track, install_born, main_settings, ran,
    service_graph,
};
use super::world_value;
use crate::l2_common::facts::{named_session_write, registry_of, test_rules};
use crate::l2_common::{
    Rig, STEP_120, ServiceScript, cycle_with, main_graph, main_service, service_lots, spec,
    wait_for, within, within_alone,
};

/// Fixed (test): the lots of service, each bringing a birth, after the switch to lockstep.
const BIRTHS_AFTER: u64 = 8;

/// The sets of the settings the tracks of these tests read.
const SETS: [(&str, &SettingSetDecl); 2] = [
    ("tally", TallyBoundarySettings::DECL),
    ("tally", TallyPlaySettings::DECL),
];

/// A facade that hands its births and its removals to the next lot of service of the main track,
/// and its graphs to the next lot of their track; it keeps what comes back.
struct Facade {
    main: TrackId,
    births: Vec<TrackBirth>,
    removals: Vec<TrackRemoval>,
    /// The tracks the conductor said removed, in the order it said.
    removed: Vec<TrackId>,
    graphs: Option<(TrackId, CompiledTrackGraphs)>,
    back: Vec<ServiceBundle>,
    /// The tracks whose graph of steps the conductor said installed, in the order it said.
    installed: Vec<TrackId>,
}

impl ServiceSource for Facade {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        let graphs = self.graphs.as_ref().is_some_and(|(of, _)| *of == track);
        if graphs || (track == self.main && !self.births.is_empty()) {
            ServiceDemand::GRAPHS
        } else if track == self.main && !self.removals.is_empty() {
            ServiceDemand::TRACKS
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        let mut bundle = ServiceBundle::new(track, demand);
        if track == self.main {
            bundle.births = core::mem::take(&mut self.births);
            bundle.removals = core::mem::take(&mut self.removals);
        }
        if self.graphs.as_ref().is_some_and(|(of, _)| *of == track) {
            bundle.graphs = self.graphs.take().map(|(_, graphs)| Box::new(graphs));
        }
        bundle
    }

    fn give_back(&mut self, bundle: ServiceBundle) {
        self.back.push(bundle);
    }

    fn step_graph_installed(&mut self, track: TrackId) {
        self.installed.push(track);
    }

    fn track_removed(&mut self, track: TrackId) {
        self.removed.push(track);
    }
}

impl Facade {
    /// A facade of the main track `main`, with nothing to hand.
    fn of(main: TrackId) -> Self {
        Self {
            main,
            births: Vec::new(),
            removals: Vec::new(),
            removed: Vec::new(),
            graphs: None,
            back: Vec::new(),
            installed: Vec::new(),
        }
    }

    /// The removals that came back, in the order they came.
    fn removals_back(&self) -> impl Iterator<Item = &TrackRemoval> {
        self.back.iter().flat_map(|bundle| &bundle.removals)
    }
}

/// A conductor whose main track carries a settings service of the sets of these tests, with
/// the registry of the commands of the tally; and the facade of the tests.
fn main_rig() -> (Rig, Facade, Arc<Registry>) {
    main_rig_of(tally_commands_on, registry_of(&SETS))
}

/// A conductor as `main_rig` makes it, its registry of commands made by `commands` on the clock
/// of the scheduler, its main track carrying a settings service of `settings`.
fn main_rig_of(
    commands: fn(Option<MonotonicClock>) -> Registry,
    settings: SettingsRegistry,
) -> (Rig, Facade, Arc<Registry>) {
    main_rig_at(&FrameSettings::default(), commands, settings)
}

/// A conductor as `main_rig_of` makes it, run at `frame`.
fn main_rig_at(
    frame: &FrameSettings,
    commands: fn(Option<MonotonicClock>) -> Registry,
    settings: SettingsRegistry,
) -> (Rig, Facade, Arc<Registry>) {
    let mut rig = Rig::new(2, frame);
    // The registry on the clock of the scheduler, as the facade builds it.
    let registry = Arc::new(commands(Some(rig.scheduler.clock())));
    let template = ServiceTemplate::main(Arc::clone(&registry));
    let service = service_graph(&rig, template);
    let (main, _) = add_served_track(&mut rig, "l3b.birth_main", &[], false, service);
    let mut settings = Box::new(test_settings_service(settings));
    // A value every track reads, which a track born later takes in its copies.
    assert!(
        settings
            .push(named_session_write(
                "tally.play.max_per_tick",
                SettingValue::Unsigned(9)
            ))
            .is_ok()
    );
    install_born(&mut rig, &mut settings, main, "main");
    rig.conductor
        .set_settings_service(main_settings(&registry, settings));
    let mut facade = Facade::of(main);
    // A first lot of service applies the value written.
    rig.ask_service(main);
    let start = rig.conductor.time();
    rig.settle_with(&mut facade, start);
    (rig, facade, registry)
}

/// The types of the worlds of the tally, frozen.
fn tally_types() -> t3dd_ecs::FrozenTypes {
    match tally_registry().freeze() {
        Ok(types) => types,
        Err(error) => panic!("the types of the tally freeze: {error}"),
    }
}

/// A track to be born whose graph of steps plays the commands of `registry`, its two graphs
/// compiled for `compiled_for`, or for the identity reserved when it is `None`.
fn birth(rig: &Rig, registry: &Arc<Registry>, compiled_for: Option<WorldId>) -> TrackBirth {
    birth_of(rig, registry, compiled_for, tally_types())
}

/// A track to be born as `birth` makes it, its world of the types `types`.
fn birth_of(
    rig: &Rig,
    registry: &Arc<Registry>,
    compiled_for: Option<WorldId>,
    types: FrozenTypes,
) -> TrackBirth {
    let rules = test_rules();
    let reserved = WorldId::reserve();
    let target = StepTarget {
        world: compiled_for.unwrap_or_else(|| reserved.id()),
        types: &types,
        authority: rules.authority_check,
        settings: None,
    };
    let step = StepTemplate::ordinary()
        .with_commands(Arc::clone(registry), TALLY_READER)
        .assemble(&target, &[]);
    let graphs = track_graphs(rig, step, None);
    let spec = spec("l3b.born", Rate::whole(120), StepMode::Fixed, false);
    let mut birth = TrackBirth::new(reserved, types, rules, spec, graphs);
    birth.name = Some(name_key("born"));
    birth
}

/// A conductor where one track was born, at home, before its step 0: the rig, the facade and
/// the track born.
fn born() -> (Rig, Facade, TrackId) {
    let (rig, facade, track, _) = born_of();
    (rig, facade, track)
}

/// A conductor where one track was born, as `born` makes it, and the registry of the commands
/// its graphs play.
fn born_of() -> (Rig, Facade, TrackId, Arc<Registry>) {
    born_with(tally_commands_on)
}

/// A conductor where one track was born, as `born_of` makes it, the registry of the commands made
/// by `commands`.
fn born_with(
    commands: fn(Option<MonotonicClock>) -> Registry,
) -> (Rig, Facade, TrackId, Arc<Registry>) {
    let (mut rig, mut facade, registry) = main_rig_of(commands, registry_of(&SETS));
    let born = birth(&rig, &registry, None);
    let place = born_in(&mut rig, &mut facade, born);
    (rig, facade, place, registry)
}

/// `birth` born at the next lot of service of the main track of `rig`: its place.
fn born_in(rig: &mut Rig, facade: &mut Facade, birth: TrackBirth) -> TrackId {
    let start = rig.conductor.time();
    facade.births.push(birth);
    rig.settle_with(facade, start);
    let place = facade
        .back
        .iter()
        .flat_map(|bundle| &bundle.births)
        .find_map(|birth| {
            assert!(birth.refused.is_none(), "{:?}", birth.refused);
            birth.place
        });
    let Some(place) = place else {
        panic!("the birth came back with its place");
    };
    place
}

/// A link of the tests, which declares that it goes with its target.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "tether.tie")]
#[component(relation(targets = "many", on_target_destroyed = "remove"))]
struct Tie;

/// The module of the link of the tests.
static TETHER: ComponentSet = component_set!(tether: Tie);

/// The settings of these tests, with the setting of the links, its key of `Tie` given
/// `DestroySource` in the file of the project.
fn tethered_settings(types: &TypeRegistry) -> Result<SettingsRegistry, String> {
    let keys = relation_keys(types.component_sets()).map_err(|refused| refused.to_string())?;
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    builder.declare_keys(RELATION_KEYS, &keys);
    for (module, set) in SETS {
        builder
            .add_set(ModuleName(module), set)
            .map_err(|refused| refused.to_string())?;
    }
    for set in RELATION_SETS {
        builder
            .add_set(t3dd_ecs::MODULE_NAME, set)
            .map_err(|refused| refused.to_string())?;
    }
    let (head, tail) =
        t3dd_settings::key_template_parts(EcsRelationSettings::ON_TARGET_DESTROYED_NAME);
    let name = format!("{head}tether_tie{tail}");
    let rule = OnTargetDestroyed::DestroySource.to_value();
    let file = t3dd_settings::test_support::project_file(builder.decl_index(), &[(&name, rule)]);
    builder.add_source_file(file);
    builder
        .freeze()
        .map(|(registry, _)| registry)
        .map_err(|refused| refused.to_string())
}

/// What a track born by the service makes of a link whose target is destroyed: whether the
/// source is still there.
fn source_kept_in_a_born_track() -> Result<bool, String> {
    let mut types = tally_registry();
    types.declare(&TETHER);
    let (mut rig, mut facade, registry) =
        main_rig_of(tally_commands_on, tethered_settings(&types)?);
    let frozen = types.freeze().map_err(|refused| refused.to_string())?;
    let born = birth_of(&rig, &registry, None, frozen);
    let place = born_in(&mut rig, &mut facade, born);
    let world = &mut rig.home_lot(place).world;
    let tie = type_key::<Tie>(world).map_err(|refused| refused.to_string())?;
    let target = world
        .create_now(&mut ReflectedValues(&[]))
        .map_err(|refused| refused.to_string())?;
    let source = world
        .create_now(&mut ReflectedValues(&[]))
        .map_err(|refused| refused.to_string())?;
    world
        .relate_now(tie, source, target, &Tie)
        .map_err(|refused| refused.to_string())?;
    world
        .destroy_now(target)
        .map_err(|refused| refused.to_string())?;
    Ok(world.contains(source))
}

/// A track born by the service reads the rule of its links by their names in the registry, as
/// the main track does (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md amendment 79 point 1): its key given
/// `DestroySource`, the source goes with its target. Fault caught: the names of the keys
/// learnt at the start of the host only, a track born later keeping the rule its type declares
/// (the link removed, the source kept).
#[test]
fn a_born_track_takes_the_rule_set_for_its_links() {
    let kept = within(source_kept_in_a_born_track);
    assert_eq!(kept, Ok(false), "the source destroyed with its target");
}

#[test]
fn born_track_has_its_graphs_before_step_0() {
    within(|| {
        let (mut rig, mut facade, track) = born();
        assert_eq!(rig.conductor.tracks().len(), 2);
        assert!(rig.conductor.track_slots(track).is_some());
        assert_eq!(rig.conductor.track_steps(track), Some(0));
        assert_eq!(rig.conductor.status().events.births, 1);
        // Born paused: it waits for its first step until it is resumed, then plays on the
        // graphs installed when it was added.
        let start = rig.conductor.time();
        let sim = rig.sim_mut(track);
        assert!(matches!(
            sim.state,
            t3dd_frame::track::TrackState::Paused { .. }
        ));
        sim.resume(start);
        for step in 0..3 {
            rig.settle_with(
                &mut facade,
                start.saturating_add(NanoDuration(step * STEP_120)),
            );
        }
        assert!(rig.conductor.track_steps(track) > Some(0));
    });
}

#[test]
fn born_track_settings_inserted_before_step_0() {
    within(|| {
        let (mut rig, _, track) = born();
        let lot = rig.home_lot(track);
        // The value every track reads, in the copies of the world born, before any step.
        assert_eq!(
            world_value(&lot.world, TallyPlaySettings::MAX_PER_TICK),
            Some(SettingValue::Unsigned(9))
        );
        // The bounds the boundary read come from those copies.
        assert_eq!(
            lot.boundary.play_limits().map(|limits| limits.max_per_tick),
            Some(9)
        );
    });
}

#[test]
fn born_track_opens_its_commands_before_step_0() {
    within(|| {
        let (mut rig, _, track) = born();
        let lot = rig.home_lot(track);
        assert!(lot.boundary.is_open());
        assert_eq!(lot.plan.first.0, 0);
    });
}

#[test]
fn player_zero_born_with_a_played_world() {
    within(|| {
        let (mut rig, _, track) = born();
        let lot = rig.home_lot(track);
        let Ok(players) = lot.world.resource::<PlayerTable>() else {
            panic!("the world born has its players");
        };
        let ids: Vec<PlayerId> = players.rows().iter().map(|row| row.id).collect();
        assert_eq!(ids, vec![PlayerId::FIRST_LOCAL]);
    });
}

#[test]
fn birth_refusals_go_back_with_the_bundle() {
    within(|| {
        let (mut rig, mut facade, registry) = main_rig();
        let start = rig.conductor.time();
        // Graphs compiled for another world: their binding is refused at S2.
        let other = WorldId::reserve();
        facade.births.push(birth(&rig, &registry, Some(other.id())));
        rig.settle_with(&mut facade, start);
        let births: Vec<&TrackBirth> = facade
            .back
            .iter()
            .flat_map(|bundle| &bundle.births)
            .collect();
        assert_eq!(births.len(), 1);
        assert!(births.iter().all(|birth| birth.refused.is_some()));
        // The graphs come back with it, and the place is free again.
        assert!(births.iter().all(|birth| birth.graphs.step.is_some()));
        assert!(births.iter().all(|birth| birth.graphs.service.is_some()));
        assert_eq!(rig.conductor.tracks().len(), 1);
        assert_eq!(rig.conductor.status().events.births_refused, 1);
        let (track, _) = add_track(&mut rig, "l3b.after_refusal", &[], true);
        assert_eq!(track.to_raw(), 1, "the place reserved is free again");
    });
}

#[test]
fn a_birth_without_its_graphs_is_refused_by_its_code_and_keeps_the_one_it_brings() {
    within(|| {
        let (mut rig, mut facade, registry) = main_rig();
        let start = rig.conductor.time();
        // One birth without its graph of service, one without its graph of steps.
        let mut no_service = birth(&rig, &registry, None);
        no_service.graphs.service = None;
        facade.births.push(no_service);
        let mut no_step = birth(&rig, &registry, None);
        no_step.graphs.step = None;
        facade.births.push(no_step);
        rig.settle_with(&mut facade, start);
        let births: Vec<&TrackBirth> = facade
            .back
            .iter()
            .flat_map(|bundle| &bundle.births)
            .collect();
        assert_eq!(births.len(), 2);
        assert!(births.iter().all(|birth| {
            birth.refused.as_ref().map(|error| error.code) == Some(codes::BIRTH_WITHOUT_GRAPHS)
        }));
        // The one graph each brought is still there, for the facade to see.
        assert!(births[0].graphs.step.is_some() && births[0].graphs.service.is_none());
        assert!(births[1].graphs.step.is_none() && births[1].graphs.service.is_some());
        assert_eq!(rig.conductor.tracks().len(), 1);
    });
}

#[test]
fn service_graph_installed_between_lots() {
    within(|| {
        let (mut rig, mut facade, _) = main_rig();
        let service = service_graph(&rig, ServiceTemplate::track());
        let (track, world) = add_served_track(
            &mut rig,
            "l3b.graphs",
            &[StepSystem::core(&AWAKE)],
            false,
            service,
        );
        let slots = rig.conductor.track_slots(track).cloned();
        let start = rig.conductor.time();
        rig.settle_with(&mut facade, start);
        assert!(ran(world, "trial.second").is_empty());
        // The facade compiled new graphs for the world of the track, off the frame: its next
        // lot of service binds them at S6, the conductor installs them on its return.
        let graphs = graphs_of(&mut rig, track, None);
        facade.graphs = Some((track, graphs));
        for step in 1..4 {
            rig.settle_with(
                &mut facade,
                start.saturating_add(NanoDuration(step * STEP_120)),
            );
        }
        // Installed in the slots of the track, between two of its lots: the steps after play
        // the system the new graph holds.
        assert_eq!(rig.conductor.track_slots(track).cloned(), slots);
        assert!(!ran(world, "trial.second").is_empty());
        assert_eq!(rig.conductor.status().holds.service_graphs_refused, 0);
        assert!(
            facade
                .back
                .iter()
                .filter_map(|bundle| bundle.graphs.as_deref())
                .all(CompiledTrackGraphs::is_empty)
        );
    });
}

#[test]
fn installed_step_graphs_are_told() {
    within(|| {
        let (mut rig, mut facade, _) = main_rig();
        let service = service_graph(&rig, ServiceTemplate::track());
        let (track, _) = add_served_track(
            &mut rig,
            "l3b.told",
            &[StepSystem::core(&AWAKE)],
            false,
            service,
        );
        let start = rig.conductor.time();
        rig.settle_with(&mut facade, start);
        // Lots that carry no graph of steps tell nothing.
        assert!(!facade.installed.contains(&track));
        let graphs = graphs_of(&mut rig, track, None);
        facade.graphs = Some((track, graphs));
        for step in 1..4 {
            rig.settle_with(
                &mut facade,
                start.saturating_add(NanoDuration(step * STEP_120)),
            );
        }
        // The graph the lot carried, installed on its return, is told once.
        let told = facade.installed.iter().filter(|&&of| of == track).count();
        assert_eq!(told, 1);
    });
}

/// The graphs of a track: the graph of steps `step`, compiled, and the frame's graph of
/// service; for the mode of authority `authority` when it is one the world waits for.
fn track_graphs(
    rig: &Rig,
    step: Result<StepGraph, FrameError>,
    authority: Option<AuthorityCheck>,
) -> CompiledTrackGraphs {
    let step = step.and_then(|graph| graph.compile(&rig.scheduler, None));
    let service = ServiceTemplate::track().compile(&rig.scheduler);
    let (Ok(step), Ok(service)) = (step, service) else {
        panic!("the graphs of the track compile");
    };
    CompiledTrackGraphs {
        step: Some(step),
        service: Some(service),
        authority,
    }
}

/// The graphs of `track`, the system `SECOND` in its steps, compiled for the mode of
/// authority `mode` when one is given, else for the mode of its world.
fn graphs_of(rig: &mut Rig, track: TrackId, mode: Option<AuthorityCheck>) -> CompiledTrackGraphs {
    let lot = rig.home_lot(track);
    let mut target = StepTarget::of(&lot.world);
    if let Some(mode) = mode {
        target.authority = mode;
    }
    let step = StepTemplate::ordinary().assemble(&target, &[StepSystem::core(&SECOND)]);
    track_graphs(rig, step, mode)
}

#[test]
fn a_waiting_authority_mode_launches_one_service_lot_per_retry() {
    within(|| {
        let (mut rig, mut facade, _) = main_rig();
        let service = service_graph(&rig, ServiceTemplate::track());
        let (track, _) = add_served_track(
            &mut rig,
            "l3b.mode_retry",
            &[StepSystem::core(&SECOND)],
            false,
            service,
        );
        let start = rig.conductor.time();
        for step in 0..3 {
            rig.settle_with(
                &mut facade,
                start.saturating_add(NanoDuration(step * STEP_120)),
            );
        }
        // The world held bound: the lot that brings the graphs of the mode is refused it.
        let _held = match rig.home_lot(track).world.storage_binding() {
            Ok(binding) => binding,
            Err(error) => panic!("a binding of the storage: {error}"),
        };
        let graphs = graphs_of(&mut rig, track, Some(AuthorityCheck::Remote));
        facade.graphs = Some((track, graphs));
        let at = start.saturating_add(NanoDuration(3 * STEP_120));
        let before = service_lots(&rig, track);
        // That lot, and no other at the same instant, however many cycles go by.
        for _ in 0..4 {
            rig.settle_with(&mut facade, at);
            assert_eq!(service_lots(&rig, track), before + 1);
        }
        // Its retry is due one step later: one lot then.
        let later = at.saturating_add(NanoDuration(STEP_120));
        rig.settle_with(&mut facade, later);
        assert_eq!(service_lots(&rig, track), before + 2);
        // The facade brings the graphs of the mode again: the mode waits, its retry one step
        // later. Meanwhile a lot the facade asks for goes at once, at the same instant, and so
        // does a lot the track asks for another reason.
        for lots in [before + 3, before + 4] {
            let graphs = graphs_of(&mut rig, track, Some(AuthorityCheck::Remote));
            facade.graphs = Some((track, graphs));
            rig.settle_with(&mut facade, later);
            assert_eq!(service_lots(&rig, track), lots);
        }
        rig.ask_service(track);
        rig.settle_with(&mut facade, later);
        assert_eq!(service_lots(&rig, track), before + 5);
    });
}

#[test]
fn authority_switch_never_loses_the_track() {
    within(|| {
        let (mut rig, mut facade, _) = main_rig();
        let service = service_graph(&rig, ServiceTemplate::track());
        let (track, _) = add_served_track(
            &mut rig,
            "l3b.authority",
            &[StepSystem::core(&SECOND)],
            false,
            service,
        );
        let slots = rig.conductor.track_slots(track).cloned();
        let start = rig.conductor.time();
        for step in 0..3 {
            rig.settle_with(
                &mut facade,
                start.saturating_add(NanoDuration(step * STEP_120)),
            );
        }
        // The world is held bound, as the graph before holds it until the scheduler frees its
        // body: node S6 of the lot that brings the graphs of the mode refuses the mode.
        let held = match rig.home_lot(track).world.storage_binding() {
            Ok(binding) => binding,
            Err(error) => panic!("a binding of the storage: {error}"),
        };
        let graphs = graphs_of(&mut rig, track, Some(AuthorityCheck::Remote));
        facade.graphs = Some((track, graphs));
        rig.settle_with(
            &mut facade,
            start.saturating_add(NanoDuration(3 * STEP_120)),
        );
        let before = rig.conductor.track_steps(track);
        // The graphs came back with their mode, which the world still waits for; the track
        // keeps its place and plays no step.
        let back = facade.back.iter_mut().rev().find_map(|bundle| {
            bundle
                .graphs
                .take()
                .filter(|graphs| graphs.authority.is_some())
        });
        let Some(back) = back else {
            panic!("the graphs come back with their mode");
        };
        for step in 4..6 {
            rig.settle_with(
                &mut facade,
                start.saturating_add(NanoDuration(step * STEP_120)),
            );
        }
        assert_eq!(rig.conductor.track_steps(track), before);
        assert_eq!(rig.conductor.track_slots(track).cloned(), slots);
        // Freed, the world takes the mode at the next lot of service, and the graph of the mode
        // is installed in the same slot: the track plays again.
        // The graph before frees the storage only when the scheduler frees its body: until
        // then the mode is refused again, and the graphs that come back are brought again.
        drop(held);
        facade.graphs = Some((track, *back));
        let mut step = 6;
        // A settle between two looks, kept in the fact waited for.
        let played = until_within(TEST_WAIT_LIMIT, core::time::Duration::ZERO, &mut || {
            if rig.conductor.track_steps(track) != before {
                return true;
            }
            rig.settle_with(
                &mut facade,
                start.saturating_add(NanoDuration(step * STEP_120)),
            );
            step += 1;
            if facade.graphs.is_none()
                && let Some(again) = facade.back.iter_mut().find_map(|bundle| {
                    bundle
                        .graphs
                        .take()
                        .filter(|graphs| graphs.authority.is_some())
                })
            {
                facade.graphs = Some((track, *again));
            }
            false
        });
        assert!(played, "the track never played again");
        assert_eq!(rig.conductor.track_slots(track).cloned(), slots);
        assert_eq!(
            rig.home_lot(track).world.authority_check(),
            AuthorityCheck::Remote
        );
        assert_eq!(rig.conductor.status().events.step_graphs_refused, 0);
        assert!(
            facade
                .back
                .iter()
                .all(|bundle| bundle.step_graph_refused.is_none())
        );
    });
}

/// A track removed while the conductor runs (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 46): the removal is accepted
/// by the lot of service of the main track, the track leaves the table once home, its slots of
/// graph go back to the scheduler, the facade is told once, and the board of the state sees it
/// gone.
#[test]
fn a_track_removed_at_node_s2_leaves_the_table() {
    within(|| {
        let (mut rig, mut facade, track) = born();
        assert_eq!(rig.conductor.tracks().len(), 2);
        assert!(
            holds_values_of(&mut rig, track),
            "values of its own while it lives"
        );
        let start = rig.conductor.time();
        let idle = rig.conductor.status().events.service_lots_idle;
        facade.removals.push(TrackRemoval::new(track));
        rig.settle_with(&mut facade, start);
        // The lot launched to accept it did something: never counted idle.
        assert_eq!(rig.conductor.status().events.service_lots_idle, idle);
        let removals: Vec<&TrackRemoval> = facade.removals_back().collect();
        assert_eq!(removals.len(), 1);
        assert!(removals[0].accepted && removals[0].refused.is_none());
        assert_eq!(facade.removed, vec![track], "told once");
        assert_eq!(rig.conductor.tracks().len(), 1);
        assert!(rig.conductor.tracks().get(track).is_none());
        assert!(rig.conductor.track_slots(track).is_none());
        // The next lot of the main track takes its values out of the registry; nothing is told
        // again.
        rig.settle_with(&mut facade, start.saturating_add(NanoDuration(STEP_120)));
        assert_eq!(facade.removed, vec![track]);
        assert!(
            !holds_values_of(&mut rig, track),
            "the registry holds no value of the track removed"
        );
    });
}

/// Whether the registry of the settings of the main track holds values for `track`: the value
/// every track reads, `tally.play.max_per_tick`, has a running value at its address.
fn holds_values_of(rig: &mut Rig, track: TrackId) -> bool {
    let Some(service) = rig
        .conductor
        .main_service_load()
        .and_then(|load| load.settings.as_deref())
    else {
        panic!("the settings service is home");
    };
    let registry = service.registry();
    let t3dd_settings::Lookup::Found { key, .. } =
        registry.decl_index().lookup("tally.play.max_per_tick")
    else {
        panic!("the setting is declared");
    };
    registry
        .running(
            key,
            t3dd_settings::Address::Track(t3dd_settings::TrackName::Id(track)),
        )
        .is_some()
}

/// A track whose lot of steps is out when its removal is accepted plays no lot more, and is
/// removed once that lot is home (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 46).
#[test]
fn a_track_in_flight_is_removed_once_home() {
    within_alone(|| {
        let (mut rig, mut facade, registry) = main_rig();
        let service = service_graph(&rig, ServiceTemplate::track());
        let (track, _) = add_served_track(
            &mut rig,
            "l3b.removed_out",
            &[StepSystem::core(&HOLDER)],
            false,
            service,
        );
        let start = rig.conductor.time();
        let mut step = 0;
        let steps_out;
        {
            let _held = Lift::holding(&HOLD);
            ENTERED.store(false, std::sync::atomic::Ordering::Release);
            wait_for("a lot of steps of the track held out", || {
                step += 1;
                cycle_with(
                    &mut rig.conductor,
                    &rig.scheduler,
                    &mut facade,
                    start.saturating_add(NanoDuration(step * STEP_120)),
                );
                rig.conductor.in_flight_of(track)
                    && ENTERED.load(std::sync::atomic::Ordering::Acquire)
            });
            steps_out = rig.conductor.track_steps(track);
            facade.removals.push(TrackRemoval::new(track));
            // The lot of the main track leaves and accepts it, the lot of the track still out.
            wait_for("the removal accepted", || {
                cycle_with(
                    &mut rig.conductor,
                    &rig.scheduler,
                    &mut facade,
                    start.saturating_add(NanoDuration(step * STEP_120)),
                );
                facade.removals_back().any(|removal| removal.accepted)
            });
            assert!(rig.conductor.in_flight_of(track), "its lot still out");
            assert!(facade.removed.is_empty(), "not removed while out");
            assert_eq!(rig.conductor.tracks().len(), 2);
        }
        // Its lot comes home: removed, without a lot more.
        for later in 1..4 {
            rig.settle_with(
                &mut facade,
                start.saturating_add(NanoDuration((step + later) * STEP_120)),
            );
        }
        assert_eq!(facade.removed, vec![track]);
        assert!(rig.conductor.tracks().get(track).is_none());
        assert!(steps_out.is_some());
        // A track that plays, at home when its removal is accepted: no lot of steps leaves for it
        // from then on, even at the cycle of the acceptance, where its steps are due; nor does
        // it become the main track, its graph of service the main one.
        let service = service_graph(&rig, ServiceTemplate::main(Arc::clone(&registry)));
        let (playing, _) = add_served_track(
            &mut rig,
            "l3b.removed_home",
            &[StepSystem::core(&SECOND)],
            false,
            service,
        );
        let next = step + 8;
        rig.settle_with(
            &mut facade,
            start.saturating_add(NanoDuration(next * STEP_120)),
        );
        assert!(!rig.conductor.in_flight_of(playing));
        facade.removals.push(TrackRemoval::new(playing));
        cycle_with(
            &mut rig.conductor,
            &rig.scheduler,
            &mut facade,
            start.saturating_add(NanoDuration((next + 1) * STEP_120)),
        );
        assert!(
            facade
                .removals_back()
                .any(|removal| removal.track == playing && removal.accepted),
            "accepted at this cycle"
        );
        assert!(
            !rig.conductor.in_flight_of(playing),
            "no lot of steps left once its removal was accepted"
        );
        assert!(
            rig.conductor.set_main_track(playing).is_err(),
            "a track being removed never becomes the main track"
        );
        rig.settle_with(
            &mut facade,
            start.saturating_add(NanoDuration((next + 2) * STEP_120)),
        );
        assert_eq!(facade.removed, vec![track, playing]);
    });
}

/// The main track is never removed, nor a track the table does not hold: both refused by their
/// code, the table as it was (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 46).
#[test]
fn the_main_track_is_never_removed() {
    within(|| {
        let (mut rig, mut facade, _) = main_rig();
        let start = rig.conductor.time();
        let main = facade.main;
        let nowhere = TrackId::from_raw(40);
        facade.removals.push(TrackRemoval::new(main));
        facade.removals.push(TrackRemoval::new(nowhere));
        rig.settle_with(&mut facade, start);
        let codes: Vec<_> = facade
            .removals_back()
            .map(|removal| {
                assert!(!removal.accepted);
                removal.refused.as_ref().map(|error| error.code)
            })
            .collect();
        assert_eq!(
            codes,
            vec![
                Some(conductor_codes::MAIN_TRACK_REMOVED),
                Some(t3dd_frame::track::codes::UNKNOWN_TRACK)
            ]
        );
        assert!(facade.removed.is_empty());
        assert_eq!(rig.conductor.tracks().len(), 1);
        assert!(rig.conductor.tracks().get(main).is_some());
    });
}

/// The place of a track removed is free: a birth takes it again, with graphs and values of its
/// own (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 46).
#[test]
fn a_place_removed_is_born_again() {
    within(|| {
        let (mut rig, mut facade, track, registry) = born_of();
        let start = rig.conductor.time();
        facade.removals.push(TrackRemoval::new(track));
        rig.settle_with(&mut facade, start);
        assert_eq!(facade.removed, vec![track]);
        facade.back.clear();
        facade.births.push(birth(&rig, &registry, None));
        rig.settle_with(&mut facade, start.saturating_add(NanoDuration(STEP_120)));
        let place = facade
            .back
            .iter()
            .flat_map(|bundle| &bundle.births)
            .find_map(|birth| {
                assert!(birth.refused.is_none(), "{:?}", birth.refused);
                birth.place
            });
        assert_eq!(place, Some(track), "the place removed is born again");
        assert_eq!(rig.conductor.tracks().len(), 2);
        assert_eq!(rig.conductor.track_steps(track), Some(0));
        assert_eq!(rig.conductor.status().events.births, 2);
    });
}

/// A track the host adds between a removal and the next lot of service of the main track never
/// takes the place of the track removed: that lot takes the values of this place out of the
/// registry, and would take those of the track added. The place is given again once it did.
#[test]
fn a_track_added_never_takes_a_place_not_yet_emptied() {
    within(|| {
        let (mut rig, mut facade, track) = born();
        let start = rig.conductor.time();
        facade.removals.push(TrackRemoval::new(track));
        // Removed at this cycle: the lot that takes its values out is not home yet.
        wait_for("the track removed", || {
            cycle_with(&mut rig.conductor, &rig.scheduler, &mut facade, start);
            !facade.removed.is_empty()
        });
        assert_eq!(facade.removed, vec![track]);
        let add = |rig: &mut Rig, name: &'static str| {
            let service = service_graph(rig, ServiceTemplate::track());
            add_served_track(rig, name, &[], false, service).0
        };
        let beside = add(&mut rig, "l3b.added_beside");
        assert_ne!(beside, track, "the place is not emptied yet");
        rig.settle_with(&mut facade, start.saturating_add(NanoDuration(STEP_120)));
        assert!(!holds_values_of(&mut rig, track), "taken out");
        assert_eq!(add(&mut rig, "l3b.added_again"), track);
    });
}

/// The table at its limit of tracks, one removed leaves room for another at once, its values not
/// taken out yet: the host adds a track, at a place of its own, and it plays. Fault caught: the
/// track refused until the next lot of service of the main track.
#[test]
fn a_track_removed_leaves_room_at_once_at_the_limit() {
    within(|| {
        let settings = FrameSettings {
            tracks_initial: 2,
            tracks_limit: 2,
            ..FrameSettings::default()
        };
        let (mut rig, mut facade, _) =
            main_rig_at(&settings, tally_commands_on, registry_of(&SETS));
        let add = |rig: &mut Rig, name: &'static str| {
            let service = service_graph(rig, ServiceTemplate::track());
            add_served_track(rig, name, &[StepSystem::core(&SECOND)], false, service).0
        };
        let gone = add(&mut rig, "l3b.limit_gone");
        let start = rig.conductor.time();
        rig.settle_with(&mut facade, start);
        facade.removals.push(TrackRemoval::new(gone));
        // Removed at this cycle: the lot that takes its values out is not home yet.
        wait_for("the track removed", || {
            cycle_with(&mut rig.conductor, &rig.scheduler, &mut facade, start);
            !facade.removed.is_empty()
        });
        let added = add(&mut rig, "l3b.limit_added");
        assert_ne!(added, gone, "the place is not emptied yet");
        assert_eq!(rig.conductor.tracks().len(), settings.tracks_limit);
        for step in 1..=4 {
            let at = start.saturating_add(NanoDuration(step * STEP_120));
            rig.settle_with(&mut facade, at);
        }
        assert!(rig.conductor.track_steps(added) > Some(0), "it plays");
    });
}

/// A lot of service of the main track that comes back leaves held the places still to empty: that
/// of a track removed while the lot was out, then that of a track whose values it carried and did
/// not take out, as a lot that fails. Fault caught: the places held forgotten at the return of
/// the lot, a track added taking one whose values are still in the registry.
#[test]
fn a_place_stays_held_until_a_lot_took_its_values_out() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let registry = Arc::new(tally_commands_on(Some(rig.scheduler.clock())));
        // A main graph that takes nothing out, held while the test says so.
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_graph(main_service(&rig.scheduler, &script));
        let (main, _) = add_served_track(&mut rig, "l3b.held_main", &[], false, service);
        let settings = Box::new(test_settings_service(registry_of(&SETS)));
        rig.conductor
            .set_settings_service(main_settings(&registry, settings));
        let mut facade = Facade::of(main);
        let add = |rig: &mut Rig, name: &'static str| {
            let service = service_graph(rig, ServiceTemplate::track());
            add_served_track(rig, name, &[], false, service).0
        };
        let gone = add(&mut rig, "l3b.held_gone");
        let start = rig.conductor.time();
        rig.settle_with(&mut facade, start);
        // Removed while the lot that accepted its removal is out.
        let mut held = Lift::holding(&script.hold);
        facade.removals.push(TrackRemoval::new(gone));
        wait_for("the track removed", || {
            cycle_with(&mut rig.conductor, &rig.scheduler, &mut facade, start);
            !facade.removed.is_empty()
        });
        assert_eq!(facade.removed, vec![gone]);
        for (name, left) in [
            ("l3b.held_beside", "removed while the lot was out"),
            ("l3b.held_after", "carried by the lot, not taken out"),
        ] {
            assert!(rig.conductor.in_flight_of(main), "the lot is out");
            let lots = service_lots(&rig, main);
            drop(held);
            rig.wait_lots_back("the lot back");
            // Taken back at the next cycle; the lot of service after it leaves, held.
            held = Lift::holding(&script.hold);
            wait_for("the next lot of service out", || {
                cycle_with(&mut rig.conductor, &rig.scheduler, &mut facade, start);
                service_lots(&rig, main) > lots
            });
            assert_ne!(add(&mut rig, name), gone, "{left}");
        }
        drop(held);
    });
}

/// A call sent to a track whose removal is accepted, waiting in its queue when the track goes,
/// is answered that its track closed, `command.unavailable` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 46,
/// `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.2): never left without an answer.
#[test]
fn a_call_to_a_track_being_removed_is_answered() {
    within(|| {
        let (mut rig, mut facade, track, registry) = born_of();
        let start = rig.conductor.time();
        facade.removals.push(TrackRemoval::new(track));
        // The lot of the main track leaves and accepts the removal; the track is still there.
        cycle_with(&mut rig.conductor, &rig.scheduler, &mut facade, start);
        assert!(facade.removed.is_empty(), "not removed yet");
        let mut source = super::global::calls_source();
        let invocation = t3dd_command::test_support::queued(registry.call(
            &mut source,
            t3dd_command::CallRequest::json(AddDigitCommand::NAME, r#"{"digit": 1}"#).on(track),
        ));
        rig.settle_with(&mut facade, start.saturating_add(NanoDuration(STEP_120)));
        assert_eq!(facade.removed, vec![track]);
        // Answered with its world, by a worker of the background, off the cycle of the conductor.
        let mut answer = None;
        let mut answers = t3dd_command::test_support::KeptAnswers::default();
        wait_for("the answer of the call", || {
            answer = answers.take(&registry, invocation);
            answer.is_some()
        });
        assert!(
            answer.as_ref().is_some_and(|answer| answer
                .error
                .as_ref()
                .is_some_and(|error| error.code() == t3dd_command::codes::UNAVAILABLE)),
            "{answer:?}"
        );
    });
}

/// While set, the one worker of service of the test is held: the leavings of a track removed
/// wait behind it.
static SERVICE_HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A track born at the place of a track just removed never has its table of commands closed by
/// the leavings of the track removed, let go late: they close the table only in its own
/// generation, and the track born opened another (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 46).
#[test]
fn a_track_born_after_a_removal_is_never_closed_by_it() {
    within_alone(|| {
        let (mut rig, mut facade, track, registry) = born_of();
        let start = rig.conductor.time();
        // The one worker of service held: the leavings of the track removed wait.
        let held = Lift::holding(&SERVICE_HELD);
        let entered = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mark = Arc::clone(&entered);
        let posted = rig.scheduler.spawn_boxed(
            t3dd_tasks::Band::Service,
            t3dd_tasks::TaskTraits::default(),
            Box::new(move |_context| {
                mark.store(true, std::sync::atomic::Ordering::Release);
                held_while(&SERVICE_HELD);
            }),
        );
        assert!(posted.is_ok());
        wait_for("the worker of service held", || {
            entered.load(std::sync::atomic::Ordering::Acquire)
        });
        facade.removals.push(TrackRemoval::new(track));
        rig.settle_with(&mut facade, start);
        assert_eq!(facade.removed, vec![track]);
        // A birth at the next lot of the main track.
        facade.back.clear();
        facade.births.push(birth(&rig, &registry, None));
        rig.settle_with(&mut facade, start.saturating_add(NanoDuration(STEP_120)));
        let born = facade
            .back
            .iter()
            .flat_map(|bundle| &bundle.births)
            .find_map(|birth| birth.place);
        let Some(born) = born else {
            panic!("the birth came back with its place");
        };
        // The leavings let go now, behind the hold; a probe posted after them says when.
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let probe = Arc::clone(&done);
        assert!(
            rig.scheduler
                .spawn_boxed(
                    t3dd_tasks::Band::Service,
                    t3dd_tasks::TaskTraits::default(),
                    Box::new(
                        move |_context| probe.store(true, std::sync::atomic::Ordering::Release)
                    ),
                )
                .is_ok()
        );
        drop(held);
        wait_for("the leavings let go", || {
            done.load(std::sync::atomic::Ordering::Acquire)
        });
        // The track born keeps its table: a call to it waits for its boundary.
        let ticket = registry.call(
            &mut super::global::calls_source(),
            t3dd_command::CallRequest::json(AddDigitCommand::NAME, r#"{"digit": 1}"#).on(born),
        );
        assert_eq!(born, track, "born at the place of the track removed");
        assert!(
            matches!(ticket, t3dd_command::CallTicket::Queued(_)),
            "the table of the track born {born} is open"
        );
    });
}

/// The modules a registry that plays the commands `frame.*` beside those of the tally knows.
static CONTROLLED: &[KnownModule] = &[
    KnownModule {
        name: ModuleName("tally"),
        extra_domains: &[],
        hosts: HostSet::ALL,
    },
    KnownModule {
        name: ModuleName("frame"),
        extra_domains: &[],
        hosts: HostSet::ALL,
    },
];

/// The registry of the commands of the tally and of `frame.*`, on `clock`.
fn controlled_commands(clock: Option<MonotonicClock>) -> Registry {
    super::commands::commands_on(clock, CONTROLLED, &[&super::tally::calls::SET, &FRAME_SET])
}

/// A track removed while the steps of a `frame.step` hold its answer (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 17
/// point 155 (b)): its table of commands, closed, answers the call, and the conductor posts
/// nothing more for it. One final answer, never two, never none.
#[test]
fn a_closed_table_answers_its_receipts_once() {
    within(|| {
        let (mut rig, mut facade, track, registry) = born_with(controlled_commands);
        let mut source = super::global::calls_source();
        let mut answers = t3dd_command::test_support::KeptAnswers::default();
        let mut at = rig.conductor.time();
        let mut play = |rig: &mut Rig, facade: &mut Facade, steps: u64| {
            for _ in 0..steps {
                at = at.saturating_add(NanoDuration(STEP_120));
                rig.settle_with(facade, at);
            }
        };
        let mut call = |name: &str, args: &str| {
            t3dd_command::test_support::queued(registry.call(
                &mut source,
                t3dd_command::CallRequest::json(name, args).on(track),
            ))
        };
        let pause = call(FramePauseCommand::NAME, "{}");
        play(&mut rig, &mut facade, PLAYED_BEFORE);
        let paused = answers.take_final(&registry, pause);
        assert!(
            paused
                .as_ref()
                .is_some_and(|answer| matches!(answer.status, Status::Done | Status::Unchanged)),
            "{paused:?}"
        );
        // Steps far beyond the test: the hold still holds the answer when the track goes.
        let step = call(FrameStepCommand::NAME, r#"{"steps":100000}"#);
        play(&mut rig, &mut facade, PLAYED_BEFORE);
        facade.removals.push(TrackRemoval::new(track));
        play(&mut rig, &mut facade, PLAYED_BEFORE);
        assert_eq!(facade.removed, vec![track], "removed");
        let mut finals = Vec::new();
        wait_for("the answer of the steps", || {
            while let Some(answer) = answers.take(&registry, step) {
                if answer.status != Status::Pending {
                    finals.push(answer);
                }
            }
            !finals.is_empty()
        });
        // Played on: nothing more is said of the call.
        play(&mut rig, &mut facade, PLAYED_BEFORE);
        while let Some(answer) = answers.take(&registry, step) {
            if answer.status != Status::Pending {
                finals.push(answer);
            }
        }
        assert_eq!(finals.len(), 1, "one final answer: {finals:?}");
        assert!(
            finals.iter().all(|answer| answer.error.is_some()),
            "the steps did not end: {finals:?}"
        );
    });
}

/// Fixed (test): the steps of time a test of control plays between two looks.
const PLAYED_BEFORE: u64 = 6;

/// Tracks born at the lots of service that follow `frame.clock_mode = lockstep`, no stage ever
/// kept (`007-temps-du-film-et-horloges.md`, the precision beside A42.8): the conductor refuses
/// the switch when it reads it, and a track born after is born in the mode asked before
/// lockstep, even before any track came home to be refused itself. Every cycle goes on. Fault
/// caught: a track born in lockstep, the cycle failed with `frame.lockstep_needs_output`.
#[test]
fn a_track_born_after_a_refused_lockstep_takes_the_mode_asked_before() {
    within(|| {
        let [tally_boundary, tally_play] = SETS;
        let sets = [
            tally_boundary,
            tally_play,
            ("frame", FrameTimeSettings::DECL),
        ];
        let (mut rig, mut facade, registry) = main_rig_of(tally_commands_on, registry_of(&sets));
        let lockstep = named_session_write(
            FrameTimeSettings::CLOCK_MODE_NAME,
            ClockMode::Lockstep.to_value(),
        );
        assert!(home_settings(&mut rig).push(lockstep).is_ok());
        let start = rig.conductor.time();
        for step in 0..BIRTHS_AFTER {
            facade.births.push(birth(&rig, &registry, None));
            rig.ask_service(facade.main);
            let now = start.saturating_add(NanoDuration(step * STEP_120));
            let cycled = rig.conductor.cycle(&rig.scheduler, &mut facade, now);
            assert!(cycled.is_ok(), "a birth fails no cycle: {cycled:?}");
            rig.wait_lots_back("the lots back");
        }
        let tracks: Vec<TrackId> = rig.conductor.tracks().iter().map(|(id, _)| id).collect();
        assert!(tracks.len() > 2, "tracks were born");
        for track in tracks {
            assert_eq!(
                rig.track_clock(track).mode(),
                ClockMode::Realtime,
                "{track} in the mode asked before lockstep"
            );
        }
    });
}
