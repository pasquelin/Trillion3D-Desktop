//! The run of publications a view holds, repaired by the conductor when it breaks
//! (`docs/design/frame.md` §3.9, amendment 21 points 1, 4 and 15, amendment 38): a stage added
//! late receives what never moved, a stage that skips slots and a stage whose slot is taken back
//! receive again what those slots published, a graph of steps installed for the same world goes
//! on without a complete publication, an asleep track wakes for a stage added, a resume lost to
//! a fault is sent again, and an ordinary lot carries no resume. Each view keeps the state its
//! publications gave it, as a consumer does, and is compared with the world.

/// The host and the commands of the tests of the graph of a step, which its tracks use.
#[expect(
    dead_code,
    reason = "the host and the commands of the tests of the graph of a step, shared whole: this program adds tracks only"
)]
#[path = "l3_cases/commands.rs"]
mod commands;
#[expect(
    dead_code,
    reason = "the helpers of the conductor's tests, shared whole: this program uses their scheduler, their conductor, their stages and their registry of settings only"
)]
mod l2_common;
/// The worlds, systems and tracks of the tests of the graph of a step, shared whole.
#[expect(
    dead_code,
    reason = "the worlds, systems and tracks of the tests of the graph of a step, shared whole: this program adds its own tracks through them"
)]
#[path = "l3_cases/trial.rs"]
mod trial;

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use t3dd_base::test_support::allocations_of;
use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT, held_while, until_within};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::name_key;
use t3dd_base::{NanoDuration, Nanos, Rate, TrackId};
use t3dd_command::test_support::{result_at_once, test_registry};
use t3dd_ecs::spatial::{GlobalPlacement, Placement, SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_ecs::{
    Component, ComponentSet, EcsError, EntityHandle, Query, ReflectedValues, Resource,
    ResourceRead, ResourceSet, ResourceWrite, TypeRegistry, World, WorldId, component_set, system,
};
use t3dd_frame::clock::{SimClock, StepMode};
use t3dd_frame::commands::{FRAME_SET, FrameStatus, OutputEntry, StatusBoard};
use t3dd_frame::conductor::{FrameSettings, OutputId, OutputRedraw, TrackGraphs};
use t3dd_frame::publish::DISPLAY_SET_TYPES;
use t3dd_frame::settings::PUBLISH_SETS;
use t3dd_frame::step::{STEP_RESOURCES, StepSystem, StepTarget, StepTemplate};
use t3dd_frame::track::TrackState;
use t3dd_math::WorldPosition;
use t3dd_reflect::Reflect;
use t3dd_settings::SettingSetDecl;
use t3dd_settings::SettingValue;
use t3dd_tasks::{BoundGraph, ExclusiveOutcome, GraphSlot};

use l2_common::settings::{TrialSettings, TrialTrack};
use l2_common::{ImageProbe, MS, Rig, STEP_120, TestStage, graph_of, idle_service, within};
use t3dd_frame::commands::FrameStatusCommand;
use trial::{TestSettings, add_track_in, idle};

/// The step an entity jumps at, once, by `HOP_METRES` on the first axis.
#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "suite_test.hop")]
struct Hop {
    at: u64,
}

/// The types of the jumps.
static HOP_TYPES: ComponentSet = component_set!(suite_test: Hop);

/// How far an entity jumps, at its one step.
const HOP_METRES: f64 = 1_000.0;

/// Moves each entity whose step has come by `HOP_METRES`, once: it changes nothing at any
/// other step. Declared to run at each step: it keeps its track awake.
#[system(module = "suite_test", always)]
fn hop(
    clock: ResourceRead<'_, SimClock>,
    mut rows: Query<'_, (&Hop, &mut Placement)>,
) -> Result<(), EcsError> {
    let tick = clock.tick.0;
    rows.for_each_chunk(|view| {
        let (hops, mut placements) = view.split();
        placements.write_tracked_with(hops, |placement, hop| {
            if hop.at != tick {
                return *placement;
            }
            let [x, y, z] = placement.position.to_array();
            Placement {
                position: WorldPosition::from_array([x + HOP_METRES, y, z]),
                ..*placement
            }
        });
    })
}

/// A level raised one at a time, its echo following: each jump happens when the echo reaches
/// its step, and once the level reaches its top nothing writes, so the track falls asleep.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "suite_test.level")]
struct Level {
    value: u64,
}

/// The echo of the level.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "suite_test.echo")]
struct Echo {
    value: u64,
}

/// The resources of the level and its echo.
static LEVEL_RESOURCES: ResourceSet = ResourceSet {
    module: "suite_test",
    resources: &[Level::DECL, Echo::DECL],
    events: &[],
};

/// Raises the level one above its echo, up to `top`, the step after the last jump of `hops`
/// entities.
#[system(module = "suite_test", after = "suite_test.echo_and_hop")]
fn raise_level(echo: ResourceRead<'_, Echo>, mut level: ResourceWrite<'_, Level>) {
    if echo.value == level.value && level.value < LEVEL_TOP {
        level.value += 1;
    }
}

/// The level the raise stops at: past the last jump of the scenes of the tests that sleep.
const LEVEL_TOP: u64 = FIRST_HOP + 48;

/// Echoes the level, and moves by `HOP_METRES` each entity whose step is the level echoed.
#[system(module = "suite_test")]
fn echo_and_hop(
    level: ResourceRead<'_, Level>,
    mut echo: ResourceWrite<'_, Echo>,
    mut rows: Query<'_, (&Hop, &mut Placement)>,
) -> Result<(), EcsError> {
    if echo.value == level.value {
        return Ok(());
    }
    echo.value = level.value;
    let at = level.value;
    rows.for_each_chunk(|view| {
        let (hops, mut placements) = view.split();
        placements.write_tracked_with(hops, |placement, hop| {
            if hop.at != at {
                return *placement;
            }
            let [x, y, z] = placement.position.to_array();
            Placement {
                position: WorldPosition::from_array([x + HOP_METRES, y, z]),
                ..*placement
            }
        });
    })
}

/// The steps of the first jump: the steps before it publish the scene still.
const FIRST_HOP: u64 = 6;

/// The entities that never move, beside those that jump.
const STILL: u32 = 64;

/// What a view holds of the track: the first coordinate of each entity, by its index, as its
/// publications gave it, how many complete publications it applied, its images, and the records
/// of each step it applied.
#[derive(Default)]
struct ViewState {
    rows: BTreeMap<u32, f64>,
    completes: u32,
    images: u32,
    records: BTreeMap<u64, usize>,
}

/// A view: the stage that draws it and the slot of its graph, the flag that stalls it, and its
/// state.
struct View {
    output: OutputId,
    graph: GraphSlot,
    stalled: Arc<AtomicBool>,
    state: Arc<Mutex<ViewState>>,
    /// What holds its images out, and counts them ended (`hold`, `done`).
    probe: Arc<ImageProbe>,
}

impl View {
    /// What it holds.
    fn rows(&self) -> BTreeMap<u32, f64> {
        self.state.locked().rows.clone()
    }

    /// The complete publications it applied.
    fn completes(&self) -> u32 {
        self.state.locked().completes
    }

    /// The images it drew.
    fn images(&self) -> u32 {
        self.state.locked().images
    }

    /// The records of each step it applied, by step.
    fn records(&self) -> BTreeMap<u64, usize> {
        self.state.locked().records.clone()
    }
}

/// Adds a view `name` at `hz` images a second, that shows every step or may skip, from `start`,
/// under the rule of transition: as `add_view_drawn` does.
fn add_view(rig: &mut Rig, name: &str, hz: u32, every_step: bool, start: Nanos) -> View {
    add_view_drawn(rig, name, hz, every_step, OutputRedraw::WhileAwake, start)
}

/// Adds a view `name` at `hz` images a second, that shows every step or may skip, drawn by
/// `rule`, from `start`: each image applies the steps of its slots in order, as a consumer does,
/// a complete step replacing the whole state first.
fn add_view_drawn(
    rig: &mut Rig,
    name: &str,
    hz: u32,
    every_step: bool,
    rule: OutputRedraw,
    start: Nanos,
) -> View {
    let state = Arc::new(Mutex::new(ViewState::default()));
    let held = Arc::clone(&state);
    let probe = Arc::new(ImageProbe::default());
    let holds = Arc::clone(&probe);
    let graph = graph_of(&rig.scheduler, "suite.view", move |_, input| {
        held_while(&holds.hold);
        let image = l2_common::image(input);
        image.apply_settings();
        let mut state = held.locked();
        state.images += 1;
        for slot in &image.taken {
            for step in slot.steps() {
                if step.complete {
                    state.rows.clear();
                    state.completes += 1;
                }
                let mut records = 0;
                for record in step.transforms.iter().flat_map(|lane| lane.iter()) {
                    let [x, _, _] = record.position().to_array();
                    state.rows.insert(record.instance, x);
                    records += 1;
                }
                state.records.insert(step.clock.tick.0, records);
            }
        }
        holds.done.fetch_add(1, Ordering::AcqRel);
        Ok(ExclusiveOutcome::Finish)
    });
    let mut stage = TestStage::new(graph, hz, start);
    stage.every_step = every_step;
    stage.rule = rule;
    let stalled = Arc::clone(&stage.stalled);
    let output = rig.add_stage(name_key(name), stage);
    // The graph went to the conductor, in a slot it holds.
    let Some(graph) = rig.conductor.output_graph(output) else {
        panic!("the view holds its graph");
    };
    View {
        output,
        graph,
        stalled,
        state,
        probe,
    }
}

/// The scene of `scene_from`, its jumps from `FIRST_HOP`.
fn scene(hops: u32) -> (World, BTreeMap<u32, f64>, Vec<EntityHandle>) {
    scene_from(hops, FIRST_HOP)
}

/// A world that publishes: `STILL` entities that never move, then `hops` entities that jump
/// once each, one per step from `first`. Each entity starts at its rank on the first axis.
/// Gives the world, what it holds once every jump is played (the first coordinate of each
/// entity, by its index), and its entities.
fn scene_from(hops: u32, first: u64) -> (World, BTreeMap<u32, f64>, Vec<EntityHandle>) {
    let mut types = TypeRegistry::new();
    types.declare(&SPATIAL_TYPES);
    types.declare_resources(&SPATIAL_RESOURCES);
    types.declare(&DISPLAY_SET_TYPES);
    types.declare(&HOP_TYPES);
    types.declare_resources(&STEP_RESOURCES);
    types.declare_resources(&LEVEL_RESOURCES);
    let mut world = l2_common::world_of(&types, &l2_common::facts::test_rules());
    for placed in [
        world.insert_resource(Level::default()),
        world.insert_resource(Echo::default()),
    ] {
        if let Err(error) = placed {
            panic!("a resource of the tests: {error}");
        }
    }
    // A world that publishes holds the copy of `frame.publish`, as a host that inscribes the
    // sets of the publication gives it.
    let sets: Vec<(&'static str, &'static SettingSetDecl)> =
        PUBLISH_SETS.iter().map(|&set| ("frame", set)).collect();
    let mut registry = TrialSettings::of(&sets);
    let copies = registry.track_born(TrackId::MAIN, "suite_world");
    assert!(
        world
            .install_settings(copies, registry.decl_index())
            .is_ok()
    );
    let mut truth = BTreeMap::new();
    let mut entities = Vec::new();
    for rank in 0..STILL + hops {
        let x = f64::from(rank);
        let placed = Placement {
            position: WorldPosition::from_array([x, 0.0, 0.0]),
            ..Placement::default()
        };
        let global = GlobalPlacement::default();
        let made = if rank < STILL {
            world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &placed),
                (GlobalPlacement::DECL, &global),
            ]))
        } else {
            let hop = Hop {
                at: first + u64::from(rank - STILL),
            };
            world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &placed),
                (GlobalPlacement::DECL, &global),
                (Hop::DECL, &hop),
            ]))
        };
        let Ok(entity) = made else {
            panic!("an entity of the scene");
        };
        let moved = if rank < STILL { x } else { x + HOP_METRES };
        truth.insert(entity.raw().index(), moved);
        entities.push(entity);
    }
    (world, truth, entities)
}

/// The systems of the scene.
fn systems() -> [StepSystem; 1] {
    [StepSystem::core(&HOP)]
}

/// A rig of `settings` whose one track plays `world`, its steps those of the ordinary template
/// with `systems`: the rig, the track, and the instant the play starts at.
fn rig_of(settings: &FrameSettings, world: World, systems: &[StepSystem]) -> (Rig, TrackId, Nanos) {
    let mut rig = Rig::new(2, settings);
    let service = idle(&rig);
    let (track, _) = add_track_in(
        &mut rig,
        "suite.track",
        StepTemplate::ordinary(),
        systems,
        false,
        service,
        world,
    );
    let start = rig.conductor.time();
    (rig, track, start)
}

/// Plays the steps `from..to` of the rig, each at its instant from `start`.
fn play(rig: &mut Rig, start: Nanos, from: u64, to: u64) {
    for step in from..to {
        rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
    }
}

#[test]
fn a_stage_added_late_receives_the_still_rows() {
    within(|| {
        let (world, truth, _) = scene(0);
        let (mut rig, _, start) = rig_of(&FrameSettings::default(), world, &systems());
        let first = add_view(&mut rig, "suite_first", 120, true, start);
        play(&mut rig, start, 0, 30);
        assert_eq!(first.rows(), truth, "the first view holds the scene");
        // Nothing moves any more: a stage added now would receive nothing of the scene without
        // a complete publication.
        let late = add_view(&mut rig, "suite_late", 120, true, start);
        play(&mut rig, start, 30, 60);
        assert_eq!(late.rows(), truth, "the late view holds every still row");
        assert_eq!(
            late.completes(),
            1,
            "its run opened by one complete publication"
        );
        assert_eq!(first.rows(), truth, "the first view keeps the scene");
    });
}

#[test]
fn a_skipping_stage_gets_what_it_skipped() {
    within(|| {
        let hops = 48;
        let (world, truth, _) = scene(hops);
        // Room for every slot an image of the stage that skips leaves waiting: its older ones
        // are skipped by its images, never taken back by a lot.
        let settings = FrameSettings {
            pipeline_slots: 16,
            ..FrameSettings::default()
        };
        let (mut rig, _, start) = rig_of(&settings, world, &systems());
        let master = add_view(&mut rig, "suite_master", 120, true, start);
        let skipping = add_view(&mut rig, "suite_skipping", 15, false, start);
        // Played to the step after the last jump, then to the second image of the stage after
        // it: the first may skip the last jump, the next holds it (`frame.md` amendment 38 point
        // 2 (l)).
        let mut step = FIRST_HOP + u64::from(hops);
        play(&mut rig, start, 0, step);
        let images = skipping.images();
        while skipping.images() < images + 2 {
            play(&mut rig, start, step, step + 1);
            step += 1;
        }
        let skipped = rig.conductor.steps_skipped(skipping.output).unwrap_or(0);
        assert!(skipped > 0, "the stage skipped steps");
        assert_eq!(rig.conductor.status().holds.slot_blocked, 0);
        assert_eq!(master.rows(), truth, "the master saw every step");
        assert_eq!(
            skipping.rows(),
            truth,
            "the stage that skipped holds every jump at its second image after it"
        );
        assert_eq!(skipping.completes(), 1);
    });
}

#[test]
fn a_taken_back_slot_is_published_again() {
    within(|| {
        let hops = 24;
        let (world, truth, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: 2,
            ..FrameSettings::default()
        };
        let (mut rig, _, start) = rig_of(&settings, world, &systems());
        let master = add_view(&mut rig, "suite_master", 120, true, start);
        let wall = add_view(&mut rig, "suite_wall", 120, false, start);
        // The stage that may skip draws the first steps, then nothing while every jump is
        // played: its slots wait, and the lots take them back.
        play(&mut rig, start, 0, FIRST_HOP);
        wall.stalled.store(true, Ordering::Release);
        let end = FIRST_HOP + u64::from(hops) + 4;
        play(&mut rig, start, FIRST_HOP, end);
        let taken_back = rig.conductor.steps_skipped(wall.output).unwrap_or(0);
        assert!(taken_back > 0, "slots of the wall were taken back");
        // It draws again, nothing moving any more.
        wall.stalled.store(false, Ordering::Release);
        let images = wall.images();
        play(&mut rig, start, end, end + 1);
        assert_eq!(wall.images(), images + 1, "one image of the wall");
        assert_eq!(master.rows(), truth);
        // Its first image already holds them: the lots that took its slots back published
        // them again.
        assert_eq!(
            wall.rows(),
            truth,
            "the wall holds what its slots taken back held"
        );
        assert_eq!(wall.completes(), 1);
    });
}

#[test]
fn a_new_step_graph_publishes_no_complete_state() {
    within(|| {
        let hops = 40;
        let (world, truth, _) = scene(hops);
        let (mut rig, track, start) = rig_of(&FrameSettings::default(), world, &systems());
        let view = add_view(&mut rig, "suite_view", 120, true, start);
        let swap_at = FIRST_HOP + u64::from(hops) / 2;
        play(&mut rig, start, 0, swap_at);
        // A graph of steps of the same world, bound and brought by a lot of service, as node S6
        // does for a module turned on: installed between two lots.
        let graph = step_graph_of(&mut rig, track, &systems());
        let Some(lot) = rig.conductor.track_lot(track) else {
            panic!("the track at home");
        };
        lot.service.next_step_graph = Some(graph);
        rig.ask_service(track);
        play(&mut rig, start, swap_at, FIRST_HOP + u64::from(hops) + 30);
        assert_eq!(rig.conductor.status().events.step_graphs_refused, 0);
        assert_eq!(
            view.rows(),
            truth,
            "the view holds every jump, before and after"
        );
        assert_eq!(
            view.completes(),
            1,
            "only the first step of the track publishes complete"
        );
    });
}

/// The graph of steps of the world of `track`, at home, from the ordinary template with
/// `systems`: compiled and bound to it.
fn step_graph_of(rig: &mut Rig, track: TrackId, systems: &[StepSystem]) -> BoundGraph {
    let Some(lot) = rig.conductor.track_lot(track) else {
        panic!("the track at home");
    };
    let graph = match StepTemplate::ordinary().assemble(&StepTarget::of(&lot.world), systems) {
        Ok(graph) => graph,
        Err(error) => panic!("the step is assembled: {error}"),
    };
    let compiled = match graph.compile(&rig.scheduler, None) {
        Ok(compiled) => compiled,
        Err(error) => panic!("the step compiles: {error}"),
    };
    match compiled.bind(&mut lot.world) {
        Ok(bound) => bound,
        Err(refused) => panic!("the step is bound: {}", refused.error),
    }
}

/// The worlds whose `suite_test.breaker` fails its next step, once each.
static BREAK: Mutex<Vec<WorldId>> = Mutex::new(Vec::new());

/// Fails the step it runs in, once, in a world `BREAK` names.
#[system(module = "suite_test", exclusive)]
fn breaker(world: &mut World) -> Result<(), EcsError> {
    let mut breaks = BREAK.locked();
    if let Some(at) = breaks.iter().position(|&id| id == world.id()) {
        breaks.swap_remove(at);
        return Err(EcsError::Full);
    }
    Ok(())
}

#[test]
fn a_resume_lost_to_a_fault_is_sent_again() {
    within(|| {
        let (world, truth, _) = scene(0);
        let systems = [StepSystem::core(&HOP), StepSystem::core(&BREAKER)];
        let (mut rig, track, start) = rig_of(&FrameSettings::default(), world, &systems);
        let _first = add_view(&mut rig, "suite_first", 120, true, start);
        play(&mut rig, start, 0, 10);
        // A stage added, then the lot that carries its resume fails after node 1 gave it to the
        // publication: the track pauses on the fault.
        let late = add_view(&mut rig, "suite_late", 120, true, start);
        let world = rig.home_lot(track).world.id();
        BREAK.locked().push(world);
        play(&mut rig, start, 10, 12);
        let paused = |rig: &Rig| {
            rig.conductor
                .tracks()
                .get(track)
                .is_some_and(|sim| matches!(sim.state, TrackState::Paused { .. }))
        };
        assert!(paused(&rig), "the track paused on its fault");
        assert!(late.rows().is_empty());
        // A graph of steps installed before the next step: its publication, born « never »,
        // takes the resume sent again, never the last version published.
        let graph = step_graph_of(&mut rig, track, &systems);
        let Some(lot) = rig.conductor.track_lot(track) else {
            panic!("the track at home");
        };
        lot.service.next_step_graph = Some(graph);
        rig.ask_service(track);
        play(&mut rig, start, 12, 14);
        assert_eq!(rig.conductor.status().events.step_graphs_refused, 0);
        let now = start.saturating_add(NanoDuration(14 * STEP_120));
        rig.sim_mut(track).resume(now);
        play(&mut rig, start, 14, 40);
        assert_eq!(late.rows(), truth, "the late view holds every still row");
    });
}

#[test]
fn an_asleep_track_wakes_for_a_new_stage() {
    within(|| {
        let (world, truth, _) = scene(0);
        // No system: the scene never changes, the track falls asleep.
        let (mut rig, track, start) = rig_of(&FrameSettings::default(), world, &[]);
        let first = add_view(&mut rig, "suite_first", 120, true, start);
        play(&mut rig, start, 0, 30);
        assert_eq!(first.rows(), truth);
        assert!(asleep(&rig, track), "the still track sleeps");
        let late = add_view(&mut rig, "suite_late", 120, true, start);
        play(&mut rig, start, 30, 60);
        assert_eq!(late.rows(), truth, "the late view holds every still row");
        assert_eq!(late.completes(), 1);
        assert!(asleep(&rig, track), "the track sleeps again once published");
    });
}

/// Whether `track` sleeps.
fn asleep(rig: &Rig, track: TrackId) -> bool {
    rig.conductor
        .tracks()
        .get(track)
        .is_some_and(|sim| matches!(sim.state, TrackState::Asleep { .. }))
}

/// What the lots of the probe track carried.
#[derive(Default)]
struct ResumeSeen {
    lots: AtomicU64,
    resumes: AtomicU64,
}

/// A graph of steps that plays each step of its lot, closing it in its slot, and counts the
/// lots of steps, and those that carried a resume, at their first step.
fn resume_probe(rig: &Rig, seen: &Arc<ResumeSeen>) -> BoundGraph {
    let seen = Arc::clone(seen);
    graph_of(&rig.scheduler, "suite.probe", move |_, input| {
        let lot = l2_common::lot(input);
        let (first, ticks) = (lot.plan.first.0, lot.plan.ticks);
        if ticks == 0 {
            return Ok(ExclusiveOutcome::EndRun);
        }
        let carries = lot.carries_resume();
        let Some(slot) = lot.slot.as_mut() else {
            panic!("a lot of steps carries a slot");
        };
        let done = slot.end().0.saturating_sub(first);
        if done == 0 {
            seen.lots.fetch_add(1, Ordering::AcqRel);
            if carries {
                seen.resumes.fetch_add(1, Ordering::AcqRel);
            }
        }
        if slot.close_tick(SimClock::default()).is_err() {
            panic!("a slot holds every step of its lot");
        }
        if done + 1 < u64::from(ticks) {
            return Ok(ExclusiveOutcome::RepeatStep);
        }
        Ok(ExclusiveOutcome::Finish)
    })
}

#[test]
fn an_ordinary_lot_carries_no_resume() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        // A stage before the track: no run to repair.
        let _first = add_view(&mut rig, "suite_first", 120, true, start);
        let seen = Arc::new(ResumeSeen::default());
        let graphs = TrackGraphs {
            step: resume_probe(&rig, &seen),
            service: l2_common::main_graph(idle_service(&rig.scheduler)),
            more: Vec::new(),
        };
        let spec = l2_common::spec("suite.probe", Rate::whole(120), StepMode::Fixed, false);
        if let Err(error) =
            rig.conductor
                .add_track(&rig.scheduler, spec, l2_common::world(), graphs)
        {
            panic!("the track was not added: {error}");
        }
        play(&mut rig, start, 0, 10);
        let lots = seen.lots.load(Ordering::Acquire);
        assert!(lots > 0);
        // Ordinary lots: none carries a resume, and none allocates on the conductor.
        let allocations = allocations_of!(|| play(&mut rig, start, 10, 400));
        assert_eq!(allocations, 0, "an ordinary lot allocates nothing");
        assert!(seen.lots.load(Ordering::Acquire) > lots + 100);
        assert_eq!(
            seen.resumes.load(Ordering::Acquire),
            0,
            "no ordinary lot carried a resume"
        );
        // A stage added to a track that never published asks nothing either: its first
        // publication is complete anyway.
        let _second = add_view(&mut rig, "suite_second", 120, true, start);
        play(&mut rig, start, 400, 402);
        assert_eq!(seen.resumes.load(Ordering::Acquire), 0);
    });
}

/// The patience of the tests of a hidden stage, in milliseconds: six steps at 120 a second.
const HIDDEN_AFTER_MS: u32 = 50;

#[test]
fn a_hidden_stage_makes_nothing_published_again() {
    within(|| {
        let hops = 160;
        let (world, truth, _) = scene(hops);
        // Two slots a track, and a short patience: the slots of the hidden stage are taken back
        // at each lot, and it counts as hidden after 50 ms, six steps.
        let settings = FrameSettings {
            pipeline_slots: 2,
            hidden_after_ms: HIDDEN_AFTER_MS,
            ..FrameSettings::default()
        };
        let (mut rig, _, start) = rig_of(&settings, world, &systems());
        let master = add_view(&mut rig, "suite_master", 120, true, start);
        let hidden = add_view(&mut rig, "suite_hidden", 120, false, start);
        play(&mut rig, start, 0, FIRST_HOP);
        // Hidden while every jump is played: one jump a step.
        hidden.stalled.store(true, Ordering::Release);
        let end = FIRST_HOP + u64::from(hops);
        play(&mut rig, start, FIRST_HOP, end + 4);
        assert!(rig.conductor.steps_skipped(hidden.output).unwrap_or(0) > 0);
        // Past the patience, each step publishes its own jump alone: nothing again for the
        // hidden stage.
        let settled = FIRST_HOP + 2 * u64::from(HIDDEN_AFTER_MS) * MS / STEP_120;
        let records = master.records();
        let again: Vec<(u64, usize)> = records
            .range(settled..end)
            .filter(|&(_, &records)| records > 1)
            .map(|(&tick, &records)| (tick, records))
            .collect();
        assert!(records.range(settled..end).count() > 100);
        assert_eq!(again, [], "steps that published again for the hidden stage");
        // Back, it holds the whole scene: a complete publication, one image later.
        hidden.stalled.store(false, Ordering::Release);
        play(&mut rig, start, end + 4, end + 8);
        assert_eq!(hidden.rows(), truth, "the stage back holds the whole scene");
        assert_eq!(hidden.completes(), 2);
        assert_eq!(master.rows(), truth);
    });
}

#[test]
fn a_world_emptied_empties_an_on_demand_stage() {
    within(|| {
        let (world, truth, entities) = scene(0);
        let (mut rig, track, start) = rig_of(&FrameSettings::default(), world, &systems());
        let on_demand = add_view_drawn(
            &mut rig,
            "suite_on_demand",
            120,
            true,
            OutputRedraw::OnDemand,
            start,
        );
        play(&mut rig, start, 0, 10);
        assert_eq!(on_demand.rows(), truth);
        // Every row destroyed, then a stage added: its run opens by a complete publication
        // without a row, which the stage on demand draws and applies.
        let lot = rig.home_lot(track);
        for entity in entities {
            assert!(lot.world.destroy_now(entity).is_ok());
        }
        let _late = add_view(&mut rig, "suite_late", 120, true, start);
        play(&mut rig, start, 10, 20);
        assert_eq!(on_demand.completes(), 2, "the empty complete step is drawn");
        assert_eq!(
            on_demand.rows(),
            BTreeMap::new(),
            "the emptied world empties the view"
        );
    });
}

/// Plays the steps `from..to` of the rig, and says whether `track` owed a publication after any
/// of them.
fn play_owing(rig: &mut Rig, track: TrackId, start: Nanos, from: u64, to: u64) -> bool {
    let mut owed = false;
    for step in from..to {
        play(rig, start, step, step + 1);
        owed = owed || rig.conductor.owes_publication(track);
    }
    owed
}

#[test]
fn a_refused_image_moves_no_run() {
    within(|| {
        let hops = 48;
        let (world, truth, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: 16,
            ..FrameSettings::default()
        };
        let (mut rig, _, start) = rig_of(&settings, world, &systems());
        let _master = add_view(&mut rig, "suite_master", 120, true, start);
        let wall = add_view(&mut rig, "suite_wall", 40, false, start);
        let refused_from = FIRST_HOP + 8;
        play(&mut rig, start, 0, refused_from);
        // The graph of its image out of its slot: every image of the wall is refused, its slots
        // given back unread, while jumps are played.
        let kept = match rig.scheduler.clear_graph(wall.graph) {
            Ok(Some(kept)) => kept,
            Ok(None) => panic!("the slot held the graph of the image"),
            Err(error) => panic!("the graph was not cleared: {error}"),
        };
        play(&mut rig, start, refused_from, refused_from + 12);
        assert!(
            rig.conductor.status().run_refused[t3dd_frame::conductor::LotKind::Image.rank()] > 0
        );
        if let Err(refused) = rig.scheduler.install_graph(wall.graph, kept) {
            panic!("not installed again: {}", refused.error);
        }
        play(
            &mut rig,
            start,
            refused_from + 12,
            FIRST_HOP + u64::from(hops) + 30,
        );
        assert_eq!(
            wall.rows(),
            truth,
            "the wall holds every jump its refused images missed"
        );
    });
}

#[test]
fn a_track_that_owes_is_woken_and_paid() {
    within(|| {
        let hops = 40;
        let (world, truth, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: 16,
            ..FrameSettings::default()
        };
        // Its level and echo keep it awake no longer than the jumps last: it falls asleep after
        // the last.
        let (mut rig, track, start) = rig_of(
            &settings,
            world,
            &[
                StepSystem::core(&ECHO_AND_HOP),
                StepSystem::core(&RAISE_LEVEL),
            ],
        );
        let master = add_view(&mut rig, "suite_master", 120, true, start);
        let wall = add_view(&mut rig, "suite_wall", 15, false, start);
        play(&mut rig, start, 0, FIRST_HOP + u64::from(hops) + 120);
        assert!(asleep(&rig, track), "the still track sleeps at the end");
        assert!(rig.conductor.steps_skipped(wall.output).unwrap_or(0) > 0);
        assert_eq!(master.rows(), truth);
        assert_eq!(
            wall.rows(),
            truth,
            "the wall holds the last jumps it skipped"
        );
        assert!(!rig.conductor.owes_publication(track));
    });
}

#[test]
fn a_slow_view_is_never_hidden() {
    within(|| {
        let hops = 120;
        let (world, truth, _) = scene(hops);
        // A short patience, under the period of the view (100 ms, twelve steps): only its own
        // periods judge it. Room for every slot it leaves waiting.
        let settings = FrameSettings {
            pipeline_slots: 16,
            hidden_after_ms: HIDDEN_AFTER_MS,
            ..FrameSettings::default()
        };
        let (mut rig, _, start) = rig_of(&settings, world, &systems());
        let _master = add_view(&mut rig, "suite_master", 120, true, start);
        let slow = add_view(&mut rig, "suite_slow", 10, false, start);
        play(&mut rig, start, 0, FIRST_HOP + u64::from(hops) + 60);
        assert!(slow.images() > 3, "the view draws");
        assert_eq!(slow.rows(), truth, "the slow view holds the whole scene");
        assert_eq!(
            slow.completes(),
            1,
            "never judged hidden: one complete publication"
        );
    });
}

#[test]
fn a_resume_kept_by_a_lot_without_a_step_is_sent_again_after_a_fault() {
    within(|| {
        let (world, truth, _) = scene(0);
        let systems = [StepSystem::core(&HOP), StepSystem::core(&BREAKER)];
        let (mut rig, track, start) = rig_of(&FrameSettings::default(), world, &systems);
        let _first = add_view(&mut rig, "suite_first", 120, true, start);
        play(&mut rig, start, 0, 10);
        // Paused, then a stage added: its resume leaves with a lot without a step, which a
        // version of the settings in the mailbox makes, and stays in it.
        let now = |step: u64| start.saturating_add(NanoDuration(step * STEP_120));
        let _ = rig.sim_mut(track).pause(now(10));
        let late = add_view(&mut rig, "suite_late", 120, true, start);
        // The sets of the publication and a set of each track, born again in the world.
        let mut sets: Vec<(&'static str, &'static SettingSetDecl)> =
            PUBLISH_SETS.iter().map(|&set| ("frame", set)).collect();
        sets.push(("trial", TrialTrack::DECL));
        let mut settings = TestSettings::new(&sets);
        settings.born(&mut rig, track, "suite_world");
        settings.write(
            &mut rig,
            track,
            "trial.track.weight@suite_world",
            SettingValue::Unsigned(1),
        );
        play(&mut rig, start, 10, 12);
        assert!(
            rig.conductor.status().holds.settings_only_lots > 0,
            "a lot without a step left"
        );
        // The next lot carries it to node 1, and fails.
        let world = rig.home_lot(track).world.id();
        BREAK.locked().push(world);
        rig.sim_mut(track).resume(now(12));
        play(&mut rig, start, 12, 14);
        let paused = rig
            .conductor
            .tracks()
            .get(track)
            .is_some_and(|sim| matches!(sim.state, TrackState::Paused { .. }));
        assert!(paused, "the track paused on its fault");
        // A graph installed before the next step: it takes the resume sent again.
        let graph = step_graph_of(&mut rig, track, &systems);
        let Some(lot) = rig.conductor.track_lot(track) else {
            panic!("the track at home");
        };
        lot.service.next_step_graph = Some(graph);
        rig.ask_service(track);
        play(&mut rig, start, 14, 16);
        rig.sim_mut(track).resume(now(16));
        play(&mut rig, start, 16, 40);
        assert_eq!(late.rows(), truth, "the late view holds every still row");
    });
}

#[test]
fn a_lot_in_fault_never_opens_a_view_on_its_resume() {
    within(|| {
        // The scene moves at every step; five slots a track, which the view added does not
        // grow (amendment 9 point 27), so that a lot continues a slot.
        let hops = 60;
        let (world, _, _) = scene(hops);
        let systems = [StepSystem::core(&HOP), StepSystem::core(&BREAKER)];
        let settings = FrameSettings {
            pipeline_slots: 5,
            ..FrameSettings::default()
        };
        let (mut rig, track, start) = rig_of(&settings, world, &systems);
        let master = add_view(&mut rig, "suite_master", 120, true, start);
        let mut step = FIRST_HOP + 10;
        play(&mut rig, start, 0, step);
        // The master's images held out: the slots wait for it, and a lot continues the last
        // one, not yet read (amendment 9 point 27). A view added, then the lot that carries its
        // resume « never » fails before it closes a step: the slot it continued holds only what
        // the lots before it published, never the whole scene, which the view must not take it
        // for (`frame.md` amendment 38 point 15).
        let late = {
            let _held_master = Lift::holding(&master.probe.hold);
            for _ in 0..3 {
                settle_but_held_by(&mut rig, at(start, step), &[&master]);
                step += 1;
            }
            let late = add_view(&mut rig, "suite_late", 120, false, start);
            BREAK.locked().push(rig.home_lot(track).world.id());
            for _ in 0..3 {
                settle_but_held_by(&mut rig, at(start, step), &[&master]);
                step += 1;
            }
            late
        };
        play(&mut rig, start, step, step + 10);
        step += 10;
        let paused = rig
            .conductor
            .tracks()
            .get(track)
            .is_some_and(|sim| matches!(sim.state, TrackState::Paused { .. }));
        assert!(paused, "the track paused on its fault");
        assert!(
            rig.conductor.owes_publication(track),
            "the resume the slot gave back is the track's again"
        );
        assert!(
            late.images() > 0 && rig.conductor.awaits_complete(track),
            "the late view drew, and still waits for the whole scene while the track pauses"
        );
        rig.sim_mut(track).resume(at(start, step));
        play(&mut rig, start, step, FIRST_HOP + u64::from(hops) + 80);
        // The step that failed played its jumps again: the master, which reads every step,
        // holds the scene.
        assert_eq!(late.rows(), master.rows(), "the late view holds the scene");
    });
}

#[test]
fn a_still_track_owes_nothing() {
    within(|| {
        let (world, truth, _) = scene(0);
        let settings = FrameSettings {
            pipeline_slots: 16,
            ..FrameSettings::default()
        };
        let (mut rig, track, start) = rig_of(&settings, world, &systems());
        let _master = add_view(&mut rig, "suite_master", 120, true, start);
        let wall = add_view(&mut rig, "suite_wall", 15, false, start);
        // Awake, nothing moving: the wall skips slots that published nothing, and loses nothing.
        let owed = play_owing(&mut rig, track, start, 0, 200);
        assert!(rig.conductor.steps_skipped(wall.output).unwrap_or(0) > 0);
        assert!(!owed, "a still track owes nothing");
        assert_eq!(wall.rows(), truth);
    });
}

#[test]
fn a_stage_added_while_the_track_plays_costs_one_complete_publication() {
    within(|| {
        let hops = 60;
        let (world, truth, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: 16,
            ..FrameSettings::default()
        };
        let (mut rig, _, start) = rig_of(&settings, world, &systems());
        let master = add_view(&mut rig, "suite_master", 120, true, start);
        play(&mut rig, start, 0, FIRST_HOP + 10);
        // A stage that may skip, added in the middle of the jumps.
        let wall = add_view(&mut rig, "suite_wall", 15, false, start);
        play(
            &mut rig,
            start,
            FIRST_HOP + 10,
            FIRST_HOP + u64::from(hops) + 60,
        );
        assert_eq!(wall.rows(), truth);
        assert_eq!(
            wall.completes(),
            1,
            "the wall opened by one complete publication"
        );
        assert_eq!(
            master.completes(),
            2,
            "the track published complete once for the wall"
        );
    });
}

#[test]
fn a_slot_taken_back_before_a_run_opens_owes_nothing() {
    within(|| {
        let hops = 40;
        let (world, _, _) = scene(hops);
        // Two slots a track: the slots of the wall, which never draws, are taken back at once,
        // partial ones past its first publication, complete or not. Hidden past the patience,
        // it waits for no complete publication any more.
        let settings = FrameSettings {
            pipeline_slots: 2,
            hidden_after_ms: HIDDEN_AFTER_MS,
            ..FrameSettings::default()
        };
        let (mut rig, track, start) = rig_of(&settings, world, &systems());
        let _master = add_view(&mut rig, "suite_master", 120, true, start);
        let wall = add_view(&mut rig, "suite_wall", 120, false, start);
        wall.stalled.store(true, Ordering::Release);
        let hidden = 2 * u64::from(HIDDEN_AFTER_MS) * MS / STEP_120;
        play(&mut rig, start, 0, hidden);
        let owed = play_owing(&mut rig, track, start, hidden, FIRST_HOP + u64::from(hops));
        assert!(rig.conductor.steps_skipped(wall.output).unwrap_or(0) > 0);
        assert!(!owed, "nothing owed to a stage whose run never opened");
    });
}

#[test]
fn an_asleep_track_wakes_for_a_stage_back_from_hidden() {
    within(|| {
        let hops = 40;
        let (world, truth, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: 16,
            hidden_after_ms: HIDDEN_AFTER_MS,
            ..FrameSettings::default()
        };
        // Its level and echo keep it awake no longer than the jumps last.
        let (mut rig, track, start) = rig_of(
            &settings,
            world,
            &[
                StepSystem::core(&ECHO_AND_HOP),
                StepSystem::core(&RAISE_LEVEL),
            ],
        );
        let _master = add_view(&mut rig, "suite_master", 120, true, start);
        let wall = add_view(&mut rig, "suite_wall", 120, false, start);
        play(&mut rig, start, 0, FIRST_HOP);
        // Hidden while every jump is played and the track falls asleep after them.
        wall.stalled.store(true, Ordering::Release);
        let end = FIRST_HOP + 2 * u64::from(hops) + 40;
        play(&mut rig, start, FIRST_HOP, end);
        assert!(
            asleep(&rig, track),
            "the track sleeps once the jumps are over"
        );
        // Back: shown again, the system asks it for an image, as a window exposed; its run
        // closed, it asks a complete publication, for which the track wakes.
        wall.stalled.store(false, Ordering::Release);
        rig.conductor.image_requests().request(wall.output);
        play(&mut rig, start, end, end + 10);
        assert_eq!(wall.rows(), truth, "the wall back holds the whole scene");
        assert!(asleep(&rig, track), "and the track sleeps again");
    });
}

#[test]
fn a_stage_waits_no_more_for_a_complete_publication_another_skipped() {
    within(|| {
        let hops = 80;
        let (world, truth, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: 16,
            ..FrameSettings::default()
        };
        let (mut rig, _, start) = rig_of(&settings, world, &systems());
        let master = add_view(&mut rig, "suite_master", 120, true, start);
        let slow = add_view(&mut rig, "suite_slow", 15, false, start);
        play(&mut rig, start, 0, FIRST_HOP + 10);
        // Added after the slow view, it reads its slots after it: the slow view frees the slot
        // of the complete publication that opens the run of the late view before it reaches it.
        let late = add_view(&mut rig, "suite_late", 120, false, start);
        play(
            &mut rig,
            start,
            FIRST_HOP + 10,
            FIRST_HOP + u64::from(hops) + 60,
        );
        assert_eq!(slow.rows(), truth);
        assert_eq!(late.rows(), truth, "the late view holds the whole scene");
        assert_eq!(
            master.completes(),
            2,
            "the first of the track, and one for the late view"
        );
    });
}

#[test]
fn partial_slots_taken_back_ask_no_complete_publication() {
    within(|| {
        let hops = 80;
        let (world, truth, _) = scene(hops);
        // The default slots, and a view at 30 images a second added in the middle of the
        // jumps: its slots are taken back between its images, most of them partial.
        let settings = FrameSettings {
            pipeline_slots: 5,
            ..FrameSettings::default()
        };
        let (mut rig, _, start) = rig_of(&settings, world, &systems());
        let master = add_view(&mut rig, "suite_master", 120, true, start);
        play(&mut rig, start, 0, FIRST_HOP + 10);
        let late = add_view(&mut rig, "suite_late", 30, false, start);
        play(
            &mut rig,
            start,
            FIRST_HOP + 10,
            FIRST_HOP + u64::from(hops) + 60,
        );
        assert!(rig.conductor.steps_skipped(late.output).unwrap_or(0) > 0);
        assert_eq!(late.rows(), truth);
        assert_eq!(
            master.completes(),
            2,
            "one complete publication for the late view, whatever was taken back"
        );
    });
}

#[test]
fn a_view_with_nothing_to_draw_is_not_given_the_whole_scene_again() {
    within(|| {
        // Still for half a second, then a jump: a view that draws only on news draws nothing
        // meanwhile, and is not taken for hidden on its next image.
        let quiet = 60_u64;
        let (world, truth, _) = scene_from(1, quiet);
        let settings = FrameSettings {
            pipeline_slots: 16,
            hidden_after_ms: HIDDEN_AFTER_MS,
            ..FrameSettings::default()
        };
        let (mut rig, _, start) = rig_of(&settings, world, &systems());
        let master = add_view(&mut rig, "suite_master", 120, true, start);
        let on_news = add_view_drawn(
            &mut rig,
            "suite_on_news",
            120,
            false,
            OutputRedraw::OnDemand,
            start,
        );
        play(&mut rig, start, 0, quiet + 20);
        assert_eq!(on_news.rows(), truth);
        assert_eq!(
            master.completes(),
            1,
            "no complete publication after the first"
        );
        assert_eq!(on_news.completes(), 1);
    });
}

#[test]
fn a_view_added_never_holds_the_slots_of_the_master() {
    within(|| {
        let hops = 40;
        let (world, truth, _) = scene(hops);
        // The default slots: a view that may skip, added while the track plays, takes every
        // slot until its run opens, but leaves one to the track.
        let (mut rig, _, start) = rig_of(&FrameSettings::default(), world, &systems());
        let master = add_view(&mut rig, "suite_master", 120, true, start);
        play(&mut rig, start, 0, FIRST_HOP);
        let late = add_view(&mut rig, "suite_late", 120, false, start);
        // It draws nothing at first: its slots wait for it, its run unopened. Then its first
        // images are held out for some steps, as a long image would be: the slots it took stay
        // out with them.
        late.stalled.store(true, Ordering::Release);
        play(&mut rig, start, FIRST_HOP, FIRST_HOP + 4);
        late.stalled.store(false, Ordering::Release);
        let held_until = FIRST_HOP + 16;
        {
            // Let go at the drop, even when an assertion fails first: a worker held would never
            // stop.
            let _held = Lift::holding(&late.probe.hold);
            for step in FIRST_HOP + 4..held_until {
                let now = start.saturating_add(NanoDuration(step * STEP_120));
                l2_common::settle_but_held(&mut rig, now, late.output, &late.probe);
            }
        }
        let end = FIRST_HOP + u64::from(hops) + 20;
        play(&mut rig, start, held_until, end);
        assert_eq!(
            rig.conductor.status().holds.slot_blocked,
            0,
            "no lot waited for a slot"
        );
        let records = master.records();
        let missing: Vec<u64> = (0..end - 4)
            .filter(|tick| !records.contains_key(tick))
            .collect();
        assert!(
            missing.is_empty(),
            "the master missed the steps {missing:?}"
        );
        assert_eq!(late.rows(), truth);
    });
}

/// Plays the rig step after step from `from` until `view` drew `images` images more: the step
/// it stopped at.
fn play_images(rig: &mut Rig, start: Nanos, from: u64, view: &View, images: u32) -> u64 {
    let target = view.images() + images;
    let mut step = from;
    while view.images() < target {
        play(rig, start, step, step + 1);
        step += 1;
        assert!(step < from + 10_000, "the view never drew");
    }
    step
}

#[test]
fn a_view_robbed_at_each_lot_is_paid_when_it_reads() {
    within(|| {
        for (before, behind, slots) in [(4, 15, 16), (15, 4, 5)] {
            let hops = 120;
            let (world, truth, _) = scene(hops);
            let settings = FrameSettings {
                pipeline_slots: slots,
                ..FrameSettings::default()
            };
            let (mut rig, _, start) = rig_of(&settings, world, &systems());
            let master = add_view(&mut rig, "suite_master", 120, true, start);
            let b = add_view(&mut rig, "suite_b", before, false, start);
            let c = add_view(&mut rig, "suite_c", behind, false, start);
            let end = FIRST_HOP + u64::from(hops);
            play(&mut rig, start, 0, end);
            let step = play_images(&mut rig, start, end, &b, 2);
            play_images(&mut rig, start, step, &c, 2);
            let case = format!("B {before} before C {behind}, {slots} slots");
            assert_eq!(b.rows(), truth, "{case}: B");
            assert_eq!(c.rows(), truth, "{case}: C");
            assert!(
                master.completes() <= 2,
                "{case}: {} complete",
                master.completes()
            );
        }
    });
}

#[test]
fn a_slow_view_behind_a_fast_one_pays_its_own_debt() {
    within(|| {
        for (before, behind) in [(15, 4), (30, 10)] {
            let hops = 120;
            let (world, truth, _) = scene(hops);
            let settings = FrameSettings {
                pipeline_slots: 16,
                ..FrameSettings::default()
            };
            let (mut rig, _, start) = rig_of(&settings, world, &systems());
            let _master = add_view(&mut rig, "suite_master", 120, true, start);
            let _b = add_view(&mut rig, "suite_b", before, false, start);
            let c = add_view(&mut rig, "suite_c", behind, false, start);
            let end = FIRST_HOP + u64::from(hops);
            play(&mut rig, start, 0, end);
            // The scene still from here: C holds every jump at its second image after the last.
            play_images(&mut rig, start, end, &c, 2);
            assert_eq!(c.rows(), truth, "B {before} before C {behind}");
        }
    });
}

#[test]
fn a_view_added_behind_another_costs_one_complete_publication() {
    within(|| {
        for behind in [4, 15, 120] {
            let hops = 80;
            let (world, truth, _) = scene(hops);
            let settings = FrameSettings {
                pipeline_slots: 16,
                ..FrameSettings::default()
            };
            let (mut rig, _, start) = rig_of(&settings, world, &systems());
            let master = add_view(&mut rig, "suite_master", 120, true, start);
            let b = add_view(&mut rig, "suite_b", 15, false, start);
            play(&mut rig, start, 0, FIRST_HOP + 10);
            let c = add_view(&mut rig, "suite_c", behind, false, start);
            let end = FIRST_HOP + u64::from(hops);
            play(&mut rig, start, FIRST_HOP + 10, end);
            // C reads only what B passes it: B holds every jump at its second image after the
            // last, C at its second image after that.
            let step = play_images(&mut rig, start, end, &b, 2);
            play_images(&mut rig, start, step, &c, 2);
            assert_eq!(c.rows(), truth, "C at {behind}");
            assert_eq!(c.completes(), 1, "C at {behind}");
            assert_eq!(
                master.completes(),
                2,
                "one complete more, for C at {behind}"
            );
        }
    });
}

#[test]
fn a_view_hidden_before_its_run_opens_gets_the_scene_back() {
    within(|| {
        let hops = 80;
        let (world, truth, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: 2,
            hidden_after_ms: HIDDEN_AFTER_MS,
            ..FrameSettings::default()
        };
        let (mut rig, _, start) = rig_of(&settings, world, &systems());
        let master = add_view(&mut rig, "suite_master", 120, true, start);
        let b = add_view(&mut rig, "suite_b", 15, false, start);
        play(&mut rig, start, 0, FIRST_HOP + 10);
        // Added, then hidden at once, before its first image: its run waits.
        let c = add_view(&mut rig, "suite_c", 120, false, start);
        c.stalled.store(true, Ordering::Release);
        let end = FIRST_HOP + u64::from(hops);
        play(&mut rig, start, FIRST_HOP + 10, end);
        // Back: shown again, the system asks it for an image.
        c.stalled.store(false, Ordering::Release);
        rig.conductor.image_requests().request(c.output);
        // C reads only what B passes it: two images of B, then two of C.
        let step = play_images(&mut rig, start, end, &b, 2);
        play_images(&mut rig, start, step, &c, 2);
        assert_eq!(c.rows(), truth, "the view back holds the whole scene");
        // The master reads every step: it sees every complete publication of the track. The
        // first, the one for C added, at most one for its return: never one per lot.
        assert!(
            master.completes() <= 3,
            "complete publications: {}",
            master.completes()
        );
        assert!(c.completes() >= 1, "C opened on a complete publication");
    });
}

#[test]
fn a_view_at_rest_is_not_hidden() {
    within(|| {
        // Still for more than the patience, then a jump at each step, the ring full: the view
        // that draws on news rests meanwhile, and is never taken for hidden.
        let quiet = 60_u64;
        let hops = 40;
        let (world, truth, _) = scene_from(hops, quiet);
        let settings = FrameSettings {
            pipeline_slots: 2,
            hidden_after_ms: HIDDEN_AFTER_MS,
            ..FrameSettings::default()
        };
        let (mut rig, _, start) = rig_of(&settings, world, &systems());
        let master = add_view(&mut rig, "suite_master", 120, true, start);
        let on_news = add_view_drawn(
            &mut rig,
            "suite_on_news",
            30,
            false,
            OutputRedraw::OnDemand,
            start,
        );
        let end = quiet + u64::from(hops);
        play(&mut rig, start, 0, end);
        // A view on news draws only on news: it holds the last jumps at its third image after them.
        play_images(&mut rig, start, end, &on_news, 3);
        assert_eq!(on_news.rows(), truth);
        assert_eq!(
            master.completes(),
            1,
            "no complete publication after the first"
        );
    });
}

#[test]
fn a_view_a_hair_late_is_not_hidden() {
    within(|| {
        // A single period is refused: an image a hair late would hide a view that draws.
        let one_period = FrameSettings {
            hidden_after_periods: 1,
            ..FrameSettings::default()
        };
        assert!(one_period.check().is_err(), "one period is refused");
        // A view at 10 images a second, a patience of a millisecond: two of its periods judge
        // it, and its images, late by up to a step, never close it.
        let hops = 120;
        let (world, truth, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: 4,
            hidden_after_ms: 1,
            ..FrameSettings::default()
        };
        let (mut rig, _, start) = rig_of(&settings, world, &systems());
        let master = add_view(&mut rig, "suite_master", 120, true, start);
        let slow = add_view(&mut rig, "suite_slow", 10, false, start);
        let end = FIRST_HOP + u64::from(hops);
        play(&mut rig, start, 0, end);
        play_images(&mut rig, start, end, &slow, 2);
        assert_eq!(slow.rows(), truth);
        assert_eq!(slow.completes(), 1, "never closed");
        assert_eq!(master.completes(), 1);
    });
}

#[test]
fn a_hidden_view_does_not_starve_the_view_behind_it() {
    within(|| {
        let hops = 80;
        let (world, truth, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: 2,
            hidden_after_ms: HIDDEN_AFTER_MS,
            ..FrameSettings::default()
        };
        let (mut rig, _, start) = rig_of(&settings, world, &systems());
        let _master = add_view(&mut rig, "suite_master", 120, true, start);
        let hidden = add_view(&mut rig, "suite_hidden", 120, false, start);
        let behind = add_view(&mut rig, "suite_behind", 120, false, start);
        hidden.stalled.store(true, Ordering::Release);
        let end = FIRST_HOP + u64::from(hops);
        play(&mut rig, start, 0, end);
        play_images(&mut rig, start, end, &behind, 2);
        assert_eq!(
            behind.rows(),
            truth,
            "the view behind a hidden one holds the scene"
        );
    });
}

#[test]
fn the_runs_are_read_by_command() {
    within(|| {
        // `frame.status` says, by stage and by track, the run of each view, whether the stage
        // is hidden, and the complete publications each run opened on (`frame.md` amendment 38
        // point 15 (e)): a hidden view before a view that draws, then back; a track named, its
        // runs alone.
        let hops = 80;
        let (world, truth, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: 2,
            hidden_after_ms: HIDDEN_AFTER_MS,
            ..FrameSettings::default()
        };
        let (mut rig, track, start) = rig_of(&settings, world, &systems());
        let (board, reader) = StatusBoard::new();
        rig.conductor.set_status_board(Some(Box::new(board)));
        let registry = test_registry(&[&FRAME_SET], vec![Box::new(reader) as _])
            .unwrap_or_else(|said| panic!("{said}"));
        let status_of = |args: &str| -> FrameStatus {
            result_at_once(&registry, FrameStatusCommand::NAME, args)
        };
        // The runs of the main track alone, named.
        let main_args = format!("{{\"track\":\"{}\"}}", track.to_raw());
        let status = || status_of(&main_args);

        let master = add_view(&mut rig, "suite_master", 120, true, start);
        let hidden = add_view(&mut rig, "suite_hidden", 120, false, start);
        let behind = add_view(&mut rig, "suite_behind", 120, false, start);
        hidden.stalled.store(true, Ordering::Release);
        let end = FIRST_HOP + u64::from(hops);
        play(&mut rig, start, 0, end);
        play_images(&mut rig, start, end, &behind, 2);
        assert_eq!(behind.rows(), truth);
        let said = status();
        let of = |said: &FrameStatus, view: &View| -> OutputEntry {
            match said
                .outputs
                .iter()
                .find(|entry| entry.output == u32::from(view.output.to_raw()))
            {
                Some(entry) => entry.clone(),
                None => panic!("the stage said"),
            }
        };
        let track = u32::from(track.to_raw());
        let master_said = of(&said, &master);
        // Each stage is said by the name it was added with (`frame.md` amendment 14 point 137
        // (c)).
        assert_eq!(master_said.name, "suite_master");
        assert_eq!(of(&said, &hidden).name, "suite_hidden");
        assert!(
            !master_said.hidden && master_said.runs.is_empty(),
            "the master has no run"
        );
        let run = |entry: &OutputEntry| -> Vec<(u32, String, u64)> {
            entry
                .runs
                .iter()
                .map(|run| (run.track, run.run.clone(), run.complete_publications))
                .collect()
        };
        let behind_said = of(&said, &behind);
        assert!(!behind_said.hidden, "the view behind draws");
        assert_eq!(
            run(&behind_said),
            vec![(track, "open".to_owned(), 1)],
            "open, on its one complete publication"
        );
        let hidden_said = of(&said, &hidden);
        assert!(hidden_said.hidden, "the stalled view is hidden");
        assert_eq!(
            run(&hidden_said),
            vec![(track, "closed".to_owned(), 0)],
            "closed: it costs nothing"
        );
        // Back: it draws again, receives the scene, its run open on one complete publication.
        hidden.stalled.store(false, Ordering::Release);
        play(&mut rig, start, end + 2, end + 40);
        assert_eq!(hidden.rows(), truth);
        let hidden_said = of(&status(), &hidden);
        assert!(!hidden_said.hidden, "shown again");
        assert_eq!(run(&hidden_said), vec![(track, "open".to_owned(), 1)]);
        // A second track, still: its views have runs of their own, said when no track is named,
        // never with the track named.
        let (still, _, _) = scene(0);
        let service = idle(&rig);
        let (other, _) = add_track_in(
            &mut rig,
            "suite.other",
            StepTemplate::ordinary(),
            &systems(),
            false,
            service,
            still,
        );
        play(&mut rig, start, end + 40, end + 60);
        let other = u32::from(other.to_raw());
        let every = of(&status_of("{}"), &behind);
        assert!(
            every.runs.iter().any(|run| run.track == other),
            "every track said when none is named"
        );
        let named = of(&status(), &behind);
        assert!(
            named.runs.iter().all(|run| run.track == track) && !named.runs.is_empty(),
            "the track named alone"
        );
    });
}

#[test]
fn a_new_loss_keeps_the_debt() {
    within(|| {
        // Two slots a track: the slots of the view are taken back at each lot, a loss each
        // time, while it draws at 15 images a second; its jumps over, the track falls asleep.
        let hops = 40;
        let (world, truth, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: 2,
            ..FrameSettings::default()
        };
        let (mut rig, track, start) = rig_of(
            &settings,
            world,
            &[
                StepSystem::core(&ECHO_AND_HOP),
                StepSystem::core(&RAISE_LEVEL),
            ],
        );
        let _master = add_view(&mut rig, "suite_master", 120, true, start);
        let view = add_view(&mut rig, "suite_view", 15, false, start);
        let end = FIRST_HOP + 2 * u64::from(hops) + 120;
        play(&mut rig, start, 0, end);
        assert_eq!(view.rows(), truth, "the view paid its debt");
        assert!(
            !rig.conductor.owes_publication(track),
            "nothing owed at the end"
        );
        assert!(asleep(&rig, track), "the track sleeps once paid");
    });
}

#[test]
fn a_debt_lot_that_publishes_nothing_pays() {
    within(|| {
        // A fast view and a slow one behind it, the jumps over: the debts of both are paid,
        // the last ones by lots that publish nothing, and the track falls asleep.
        let hops = 40;
        let (world, truth, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: 16,
            ..FrameSettings::default()
        };
        let (mut rig, track, start) = rig_of(
            &settings,
            world,
            &[
                StepSystem::core(&ECHO_AND_HOP),
                StepSystem::core(&RAISE_LEVEL),
            ],
        );
        let _master = add_view(&mut rig, "suite_master", 120, true, start);
        let b = add_view(&mut rig, "suite_b", 30, false, start);
        let c = add_view(&mut rig, "suite_c", 10, false, start);
        let end = FIRST_HOP + 2 * u64::from(hops) + 240;
        play(&mut rig, start, 0, end);
        assert_eq!(b.rows(), truth);
        assert_eq!(c.rows(), truth);
        assert!(
            !rig.conductor.owes_publication(track),
            "nothing owed at the end"
        );
        assert!(asleep(&rig, track), "the track sleeps once paid");
    });
}

#[test]
fn a_view_added_while_its_stages_are_held_gets_the_scene() {
    within(|| {
        // A few jumps, then a still scene: no news any more for a view that draws on news. The
        // fewest slots a track.
        let hops = 4;
        let (world, truth, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: usize::from(t3dd_frame::ring::MIN_RING_SLOTS),
            ..FrameSettings::default()
        };
        let (mut rig, _, start) = rig_of(&settings, world, &systems());
        let master = add_view(&mut rig, "suite_master", 120, true, start);
        let b = add_view(&mut rig, "suite_b", 120, false, start);
        let still = FIRST_HOP + u64::from(hops) + 10;
        play(&mut rig, start, 0, still);
        // B's and the master's images held out around the adding of C, which draws only on
        // news: its complete publication waits for B, kept. The lots then continue the last
        // slot of the master rather than take back (amendment 9 point 27), until the steps
        // pending hold the track: no take back is forced here, a limit said at amendment 38
        // point 14 (c); C still holds the scene, and costs a bounded number of complete
        // publications.
        let mut step = still;
        {
            let _held_b = Lift::holding(&b.probe.hold);
            let c = add_view_drawn(
                &mut rig,
                "suite_c",
                120,
                false,
                OutputRedraw::OnDemand,
                start,
            );
            // The complete publication read by the master, then waiting for B, kept.
            for _ in 0..3 {
                settle_but_held_by(&mut rig, at(start, step), &[&b]);
                step += 1;
            }
            let _held_master = Lift::holding(&master.probe.hold);
            for _ in 0..60 {
                settle_but_held_by(&mut rig, at(start, step), &[&b, &master]);
                step += 1;
            }
            drop(_held_master);
            drop(_held_b);
            // Its complete publication kept, C reads it once B draws again.
            play(&mut rig, start, step, step + 40);
            assert_eq!(c.rows(), truth, "C holds the whole scene");
            assert!(
                master.completes() <= 2 + c.completes(),
                "one complete more per image of C at most: {} for {}",
                master.completes(),
                c.completes()
            );
        }
    });
}

/// The instant of step `step` from `start`.
fn at(start: Nanos, step: u64) -> Nanos {
    start.saturating_add(NanoDuration(step * STEP_120))
}

/// Cycles at `now` until every lot and image is back but the held images of `held`.
fn settle_but_held_by(rig: &mut Rig, now: Nanos, held: &[&View]) {
    rig.cycle(now);
    // A cycle between two looks, kept in the fact waited for.
    let back = until_within(TEST_WAIT_LIMIT, core::time::Duration::ZERO, &mut || {
        let out: u64 = held
            .iter()
            .map(|view| {
                l2_common::images_made(rig, view.output)
                    .saturating_sub(view.probe.done.load(Ordering::Acquire))
            })
            .sum();
        let back = rig.conductor.in_flight() as u64 <= out;
        if !back {
            rig.cycle(now);
        }
        back
    });
    assert!(back, "lots never back");
}

#[test]
fn the_runs_allocate_nothing() {
    within(|| {
        // Losses, debts, kept complete slots, take backs and a hidden view passed, then back: a
        // fast view, a slow one, a hidden one, two slots a track. The scene moves all along.
        let hops = 400;
        let (world, _, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: 2,
            hidden_after_ms: HIDDEN_AFTER_MS,
            ..FrameSettings::default()
        };
        let (mut rig, track, start) = rig_of(&settings, world, &systems());
        let _master = add_view(&mut rig, "suite_master", 120, true, start);
        let fast = add_view(&mut rig, "suite_fast", 30, false, start);
        let slow = add_view(&mut rig, "suite_slow", 4, false, start);
        let hidden = add_view(&mut rig, "suite_hidden", 60, false, start);
        // What the window lives through, once before it: the hidden view passed, then back,
        // awaiting its complete publication, kept for it.
        let hide_and_back = |rig: &mut Rig, from: u64| -> (bool, bool) {
            let (mut owed, mut awaited) = (false, false);
            hidden.stalled.store(true, Ordering::Release);
            for step in from..from + 60 {
                play(rig, start, step, step + 1);
                owed |= rig.conductor.owes_publication(track);
            }
            hidden.stalled.store(false, Ordering::Release);
            for step in from + 60..from + 100 {
                play(rig, start, step, step + 1);
                owed |= rig.conductor.owes_publication(track);
                awaited |= rig.conductor.awaits_complete(track);
            }
            (owed, awaited)
        };
        play(&mut rig, start, 0, FIRST_HOP);
        let _ = hide_and_back(&mut rig, FIRST_HOP);
        let skipped = |rig: &Rig| {
            (
                rig.conductor.steps_skipped(fast.output).unwrap_or(0),
                rig.conductor.steps_skipped(slow.output).unwrap_or(0),
            )
        };
        let before = skipped(&rig);
        let completes = hidden.completes();
        let mut seen = (false, false);
        let allocations = allocations_of!(|| {
            seen = hide_and_back(&mut rig, FIRST_HOP + 100);
        });
        let after = skipped(&rig);
        assert_eq!(allocations, 0, "the runs allocate nothing");
        assert!(seen.0, "debts were carried in the window");
        assert!(
            seen.1,
            "the view back awaited its complete publication in the window"
        );
        assert!(after.0 > before.0, "the fast view skipped in the window");
        assert!(after.1 > before.1, "the slow view skipped in the window");
        assert!(
            hidden.completes() > completes,
            "the view hidden, closed and back received the scene in the window"
        );
    });
}

#[test]
fn a_track_added_after_its_views_keeps_its_complete_publication() {
    within(|| {
        // The views first, the track after: its first publication, complete, is kept for the
        // slow view, which skips everything else.
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let _master = add_view(&mut rig, "suite_master", 120, true, start);
        let slow = add_view(&mut rig, "suite_slow", 4, false, start);
        let (world, truth, _) = scene(0);
        let service = idle(&rig);
        let _ = add_track_in(
            &mut rig,
            "suite.track",
            StepTemplate::ordinary(),
            &systems(),
            false,
            service,
            world,
        );
        play(&mut rig, start, 0, 10);
        play_images(&mut rig, start, 10, &slow, 2);
        assert_eq!(slow.rows(), truth, "the slow view holds the scene");
    });
}

#[test]
fn a_view_on_news_at_rest_is_paid_by_a_lot_of_nothing() {
    // C draws on news: the slots of nothing the lots that carry its debt publish pass it at rest.
    an_apparent_loss_is_paid_by_a_lot_of_nothing(OutputRedraw::OnDemand);
}

#[test]
fn a_debt_lot_that_publishes_nothing_pays_an_apparent_loss() {
    an_apparent_loss_is_paid_by_a_lot_of_nothing(OutputRedraw::WhileAwake);
}

/// An apparent loss for C, drawn by `rule`: the complete publication of a view back from hidden,
/// placed before it. Nothing changes since: the lots that carry its debt publish nothing, and
/// pay it (`frame.md` amendment 38 point 2 (f)).
fn an_apparent_loss_is_paid_by_a_lot_of_nothing(rule: OutputRedraw) {
    within(move || {
        let hops = 4;
        let (world, truth, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: 16,
            hidden_after_ms: HIDDEN_AFTER_MS,
            ..FrameSettings::default()
        };
        let (mut rig, track, start) = rig_of(&settings, world, &systems());
        let _master = add_view(&mut rig, "suite_master", 120, true, start);
        let wall = add_view(&mut rig, "suite_wall", 120, false, start);
        let c = add_view_drawn(&mut rig, "suite_c", 4, false, rule, start);
        let still = FIRST_HOP + u64::from(hops) + 70;
        play(&mut rig, start, 0, still);
        wall.stalled.store(true, Ordering::Release);
        play(&mut rig, start, still, still + 200);
        wall.stalled.store(false, Ordering::Release);
        play(&mut rig, start, still + 200, still + 500);
        assert_eq!(c.rows(), truth);
        assert!(!rig.conductor.owes_publication(track), "C paid");
    });
}

#[test]
fn a_slow_view_in_front_costs_no_complete_publication() {
    within(|| {
        // A view at one image a second before one at sixty, in a steady scene that moves: the
        // view behind, which takes no slot at many images, is never taken for hidden.
        let hops = 600;
        let (world, truth, _) = scene(hops);
        let (mut rig, _, start) = rig_of(&FrameSettings::default(), world, &systems());
        let master = add_view(&mut rig, "suite_master", 120, true, start);
        let slow = add_view(&mut rig, "suite_slow", 1, false, start);
        let behind = add_view(&mut rig, "suite_behind", 60, false, start);
        let end = FIRST_HOP + u64::from(hops);
        play(&mut rig, start, 0, end);
        let step = play_images(&mut rig, start, end, &slow, 2);
        play_images(&mut rig, start, step, &behind, 2);
        assert_eq!(behind.rows(), truth);
        assert_eq!(
            master.completes(),
            1,
            "no complete publication in a steady state"
        );
    });
}
