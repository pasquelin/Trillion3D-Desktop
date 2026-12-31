//! The steps of a real track, from the rows of a world to the scene: what the extraction writes, and
//! what the intake holds of the packages of the frame loop. The track, the conductor and the stage
//! are those of the tests of the frame loop, read where they are written.

/// The host and the commands of the tests of a step, which its tracks use.
#[expect(
    dead_code,
    reason = "the host and the commands of the tests of a step, shared whole: these tests add tracks only"
)]
#[path = "../../../t3dd_frame/tests/l3_cases/commands.rs"]
mod commands;
#[expect(
    dead_code,
    reason = "the worlds, systems and tracks of the tests of a step, shared whole: these tests add their own track through them"
)]
#[path = "../../../t3dd_frame/tests/l3_cases/trial.rs"]
mod trial;

use core::num::{NonZeroU32, NonZeroUsize};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{TEST_WAIT_LIMIT, allocations_of, name_key, within_limit};
use t3dd_base::{
    FrameIndex, MonotonicClock, NS_PER_SECOND, NanoDuration, Nanos, RawHandle, TickIndex, TrackId,
};
use t3dd_ecs::spatial::{GlobalPlacement, Placement, SPATIAL_RESOURCES};
use t3dd_ecs::{
    Component as _, EcsError, EntityHandle, Query, ReflectedValues, TypeRegistry, World, system,
};
use t3dd_frame::conductor::{
    ConsumerLease, ConsumerState, FrameSettings, OutputBoard, OutputRedraw, TrackLot, WakeHandle,
};
use t3dd_frame::publish::{
    ChannelRanks, ConsumerKey, ConsumerReserve, ConsumerTracks, ConsumerWants, DISPLAY_SET_TYPES,
    SlotConsumer, SlotFeed, TransformRecord,
};
use t3dd_frame::settings::{OutputBoardSettings, PUBLISH_SETS};
use t3dd_frame::step::{STEP_RESOURCES, StepSystem, StepTarget, StepTemplate};
use t3dd_frame::test_support::{arm, publishing_lot};
use t3dd_math::{Quat, WorldPosition};
use t3dd_module::ModuleDefinition as _;
use t3dd_settings::SettingSetDecl;
use t3dd_tasks::test_support::{
    KeptRuns, bound, exclusive_node, played_lot, start_without_workers,
};
use t3dd_tasks::{
    AttachedRole, Band, CompletionPort, CoreOccupancy, ExclusiveOutcome, GraphSpec, NativeThreads,
    NodeOrigin, RunInput, RunOutcome, VersionBase,
};
use t3dd_topology::test_support::{TEST_CORES, one_level_machine};

use super::MODULE_NAME;
use super::rig::{Rig as Images, Rules};
use crate::component::{DrawFlags, LodChoice, MeshShape, MeshSource, RenderedMesh};
use crate::l2_common::settings::TrialSettings;
use crate::l2_common::{self, Rig, TestStage};
use crate::scene::delta::DeltaKind;
use crate::scene::extract::{AddedPlacements, DrawDeltas, EXTRACT_RENDERED_MESHES, PublishedRows};
use crate::scene::intake::SceneChannels;
use crate::shaders::generated::DrawDelta;
use crate::view::camera::{CameraPlace, Projection};
use crate::view::desc::{ViewKind, ViewOutputId};
use crate::view::held::HeldCamera;
use crate::view::table::ViewBoard;

/// Fixed (test): the images a second of the stage, one per step.
const STAGE_HZ: u32 = 120;

/// What a step said of an entity in the channel of the render.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Said {
    /// In the head of the step, not in a block of rows.
    head: bool,
    kind: DeltaKind,
    entity: u32,
}

/// What the consumer of the tests kept, all steps together.
#[derive(Default)]
struct Kept {
    said: Vec<Said>,
    /// The last value of each row, in their order.
    values: Vec<DrawDelta>,
    added: Vec<TransformRecord>,
}

/// A consumer that keeps what the extraction wrote.
struct Keeper {
    wants: ConsumerWants,
    reserve: ConsumerReserve,
    channels: SceneChannels,
    kept: Arc<Mutex<Kept>>,
}

impl SlotConsumer for Keeper {
    fn wants(&self) -> &ConsumerWants {
        &self.wants
    }

    fn reserve(&mut self) -> &mut ConsumerReserve {
        &mut self.reserve
    }

    fn receive(&mut self, feed: &SlotFeed<'_>) {
        if let Some(before) = feed.image.0.checked_sub(1) {
            self.reserve.release_through(FrameIndex(before));
        }
        let mut kept = self.kept.locked();
        for slot in feed.taken() {
            for step in slot.steps() {
                let lanes = slot.channel(self.channels.deltas, step);
                for (head, lanes) in [(true, lanes.head), (false, lanes.blocks)] {
                    for value in lanes.iter().flat_map(|lane| lane.iter()) {
                        let Some(kind) = value.kind() else {
                            panic!("a value no writer writes");
                        };
                        if kind != DeltaKind::Header {
                            kept.said.push(Said {
                                head,
                                kind,
                                entity: value.entity_index,
                            });
                            kept.values.push(*value);
                        }
                    }
                }
                let added = slot.channel(self.channels.added, step);
                kept.added.extend(added.values().copied());
            }
        }
    }
}

/// A world the render extracts, its one track and its stage.
struct Play {
    rig: Rig,
    track: TrackId,
    start: Nanos,
    /// The next step.
    next: u64,
    stage: (t3dd_frame::conductor::OutputId, u32),
    channels: SceneChannels,
    /// The slots the stage took into packages, and those it lent.
    taken: Arc<AtomicU32>,
    lent: Arc<AtomicU32>,
    /// While set, the images of the stage fail before they feed their consumers.
    fails: Arc<AtomicBool>,
}

/// Keeps the track awake: a world changed from outside its steps would not wake it.
#[system(module = "render", always)]
fn keep_awake() {}

/// The place of the entity of rank `rank`.
fn placed(rank: u32) -> Placement {
    Placement {
        position: WorldPosition::from_array([f64::from(rank), 0.0, 0.0]),
        ..Placement::default()
    }
}

/// Makes the entity of rank `rank`, drawn when `drawn`.
fn born(world: &mut World, rank: u32, drawn: bool) -> EntityHandle {
    let (placement, global) = (placed(rank), GlobalPlacement::default());
    let mesh = RenderedMesh::default();
    let made = if drawn {
        world.create_now(&mut ReflectedValues(&[
            (Placement::DECL, &placement),
            (GlobalPlacement::DECL, &global),
            (RenderedMesh::DECL, &mesh),
        ]))
    } else {
        world.create_now(&mut ReflectedValues(&[
            (Placement::DECL, &placement),
            (GlobalPlacement::DECL, &global),
        ]))
    };
    made.unwrap_or_else(|error| panic!("an entity: {error}"))
}

/// A world of `drawn` entities drawn, then `others` that are not, which the render extracts.
fn world_of_meshes(drawn: u32, others: u32) -> (World, Vec<EntityHandle>) {
    let mut types = TypeRegistry::new();
    types.declare_resources(&SPATIAL_RESOURCES);
    types.declare(&DISPLAY_SET_TYPES);
    // As the facade does, from what the module declares: a type its systems name and it does not
    // declare is refused here as in a game.
    let module = super::MODULE
        .declare()
        .unwrap_or_else(|error| panic!("the declaration of the module: {error}"));
    for set in module.component_sets() {
        types.declare(set);
    }
    for set in module.resource_sets() {
        types.declare_resources(set);
    }
    types.declare_resources(&STEP_RESOURCES);
    let mut world = l2_common::world_of(&types, &l2_common::facts::test_rules());
    let sets: Vec<(&'static str, &'static SettingSetDecl)> =
        PUBLISH_SETS.iter().map(|&set| ("frame", set)).collect();
    let mut registry = TrialSettings::of(&sets);
    let copies = registry.track_born(TrackId::MAIN, "render_world");
    let installed = world
        .install_settings(copies, registry.decl_index())
        .and_then(|()| world.insert_resource(PublishedRows::default()));
    assert_eq!(installed, Ok(()));
    let entities = (0..drawn + others)
        .map(|rank| born(&mut world, rank, rank < drawn))
        .collect();
    (world, entities)
}

/// The channels of the scene in the registry of `board`.
fn scene_channels(board: &OutputBoard) -> SceneChannels {
    let channels = board.channels();
    channels
        .declare_value::<DrawDeltas>(MODULE_NAME)
        .and_then(|deltas| {
            let added = channels.declare_value::<AddedPlacements>(MODULE_NAME)?;
            Ok(SceneChannels { deltas, added })
        })
        .unwrap_or_else(|error| panic!("the channels of the scene: {error}"))
}

/// Makes the room of the rows published follow `world`, as at a point of service.
fn serve_rows(world: &mut World) {
    let key = world.types().key_of::<RenderedMesh>();
    let tolerance = world.spatial_rules().unwrap_or_default().shear_tolerance;
    match world.resource_mut::<PublishedRows>() {
        Ok(mut rows) => rows.serve(key, tolerance),
        Err(error) => panic!("the rows published: {error}"),
    }
}

/// A world of `drawn` entities drawn and one that is not, the extraction in its steps.
fn play(drawn: u32) -> (Play, Vec<EntityHandle>) {
    let (world, entities) = world_of_meshes(drawn, 1);
    let mut rig = Rig::new(2, &FrameSettings::default());
    let service = trial::idle(&rig);
    let board = rig.conductor.output_board();
    let channels = scene_channels(&board);
    let (track, _) = trial::add_track_in(
        &mut rig,
        "render.track",
        StepTemplate::ordinary().with_channels(board.clone()),
        &[
            StepSystem::core(&EXTRACT_RENDERED_MESHES),
            StepSystem::core(&KEEP_AWAKE),
        ],
        false,
        service,
        world,
    );
    let start = rig.conductor.time();
    let [taken, lent] = [(); 2].map(|()| Arc::new(AtomicU32::new(0)));
    let counts = [Arc::clone(&taken), Arc::clone(&lent)];
    let fails = Arc::new(AtomicBool::new(false));
    let failing = Arc::clone(&fails);
    let mut head = exclusive_node("render.image", MODULE_NAME, move |_, input| {
        assert!(!failing.load(Ordering::Acquire), "the image fails as told");
        let image = l2_common::image(input);
        image.apply_settings();
        let instant = image.place_image();
        let report = image.feed_consumers(instant);
        let [taken, lent] = &counts;
        taken.fetch_add(report.slots_taken, Ordering::AcqRel);
        lent.fetch_add(report.lent, Ordering::AcqRel);
        Ok(ExclusiveOutcome::Finish)
    });
    // A node of the stage itself: its panic fails the image, where a system is suspended.
    head.origin = NodeOrigin::Template;
    let graph = bound(&rig.scheduler, GraphSpec::new("render.image", vec![head]));
    let mut stage = TestStage::new(graph, STAGE_HZ, start);
    stage.every_step = true;
    stage.rule = OutputRedraw::Continuous;
    stage.redraw = true;
    let stage = rig
        .try_add_stage(name_key("render_view"), stage)
        .unwrap_or_else(|error| panic!("the stage: {error}"));
    let play = Play {
        rig,
        track,
        start,
        next: 0,
        stage,
        channels,
        taken,
        lent,
        fails,
    };
    (play, entities)
}

impl Play {
    /// Inscribes `consumer` on the stage.
    fn inscribe(&mut self, consumer: Box<dyn SlotConsumer>) -> ConsumerLease {
        let (stage, generation) = self.stage;
        let board = self.rig.conductor.output_board();
        let Ok(mut lease) = board.add_consumer(stage, generation, consumer) else {
            panic!("the board takes the consumer");
        };
        self.rig.settle(self.start);
        assert_eq!(lease.state(), ConsumerState::Added);
        lease
    }

    /// Inscribes a consumer that keeps everything.
    fn keep(&mut self) -> (ConsumerLease, Arc<Mutex<Kept>>) {
        let channels = self.channels;
        let mut ranks = ChannelRanks::new();
        let pushed = [ranks.push(channels.deltas), ranks.push(channels.added)];
        assert!(pushed.iter().all(Result::is_ok));
        let wants = ConsumerWants {
            key: ConsumerKey(name_key("kept")),
            module: MODULE_NAME,
            tracks: ConsumerTracks::One(self.track),
            placements: true,
            channels: ranks,
        };
        let two = NonZeroU32::MIN.saturating_add(1);
        let mut reserve = ConsumerReserve::new(&wants, two, two)
            .unwrap_or_else(|error| panic!("a reserve: {error}"));
        let added = reserve
            .add_channel(channels.deltas)
            .and_then(|()| reserve.add_channel(channels.added));
        added.unwrap_or_else(|error| panic!("the channels of the reserve: {error}"));
        let kept = Arc::new(Mutex::new(Kept::default()));
        let keeper = Keeper {
            wants,
            reserve,
            channels,
            kept: Arc::clone(&kept),
        };
        (self.inscribe(Box::new(keeper)), kept)
    }

    /// Plays `steps` steps.
    fn steps(&mut self, steps: u64) {
        trial::play(&mut self.rig, self.start, self.next..self.next + steps);
        self.next += steps;
    }

    /// The world, home between two steps; the room of the rows published follows it, as at a point
    /// of service.
    fn world(&mut self) -> &mut World {
        let world = &mut self.rig.home_lot(self.track).world;
        serve_rows(world);
        world
    }
}

/// Empties what was kept so far.
fn forget(kept: &Mutex<Kept>) -> MutexGuard<'_, Kept> {
    let mut held = kept.locked();
    *held = Kept::default();
    held
}

/// A row new to the render, a row whose mesh, flags and level all changed in one step, and a row
/// removed give one value each: the first two in the blocks of rows, the last in the head of the
/// step. Fault to see failing: a value for each field that changed.
#[test]
fn a_rendered_row_gives_one_value() {
    l2_common::within(|| {
        let (mut play, entities) = play(3);
        let (_lease, kept) = play.keep();
        play.steps(4);
        let changed = RenderedMesh {
            mesh: MeshSource::Shape(MeshShape::sphere(2.0)),
            flags: DrawFlags {
                two_sided: true,
                ..DrawFlags::default()
            },
            lod: LodChoice {
                forced: Some(2),
                ..LodChoice::default()
            },
            ..RenderedMesh::default()
        };
        // Published once in the room of the rows published: known there from then on.
        let first = RenderedMesh::default();
        assert_eq!(play.world().insert_now(entities[1], first), Ok(()));
        play.steps(2);
        drop(forget(&kept));

        let world = play.world();
        assert_eq!(world.insert_now(entities[1], changed), Ok(()));
        let new = born(world, 9, true);
        assert_eq!(world.destroy_now(entities[0]), Ok(()));
        play.steps(3);
        let kept = kept.locked();
        let value = |head, kind, entity: EntityHandle| Said {
            head,
            kind,
            entity: entity.raw().index(),
        };
        let mut wanted = [
            value(true, DeltaKind::Remove, entities[0]),
            value(false, DeltaKind::Changed, entities[1]),
            value(false, DeltaKind::Add, new),
        ];
        let mut said = kept.said.clone();
        for list in [&mut said[..], &mut wanted[..]] {
            list.sort_by_key(|said| said.entity);
        }
        assert_eq!(said, wanted);
        // The one value of the row changed carries its whole state.
        let whole = DrawDelta::of_row(DeltaKind::Changed, entities[1].raw(), &changed, None);
        assert!(kept.values.contains(&whole));
        // The placement of the new row alone comes with it.
        let placed: Vec<u32> = kept.added.iter().map(|record| record.instance).collect();
        assert_eq!(placed, [new.raw().index()]);
    });
}

/// An entity that never moves again is given a mesh long after its last step: its placement comes
/// with its value, once. Fault to see failing: the placements left to the records of the steps,
/// which say nothing of an entity at rest.
#[test]
fn added_mesh_on_a_still_entity_gets_its_placement() {
    l2_common::within(|| {
        let (mut play, entities) = play(3);
        let (_lease, kept) = play.keep();
        play.steps(6);
        let Some(&still) = entities.last() else {
            panic!("the entity that is not drawn");
        };
        let index = still.raw().index();
        assert!(kept.locked().said.iter().all(|said| said.entity != index));
        drop(forget(&kept));
        let world = play.world();
        assert_eq!(world.insert_now(still, RenderedMesh::default()), Ok(()));
        play.steps(3);
        let kept = kept.locked();
        assert_eq!(kept.said.len(), 1);
        assert_eq!(kept.said[0].kind, DeltaKind::Add);
        let placed: Vec<(u32, [f64; t3dd_math::AXES])> = kept
            .added
            .iter()
            .map(|record| (record.instance, record.position().to_array()))
            .collect();
        assert_eq!(placed, [(index, [3.0, 0.0, 0.0])]);
    });
}

/// The intake of a scene gives the packages of an image back at the next one: its reserve of two
/// images never lends a slot, and the scene holds the whole world. Fault to see failing: the
/// packages never given back.
#[test]
fn packages_go_back_at_the_next_image() {
    within_limit(|| {
        const DRAWN: u32 = 16;
        let mut images = Images::reference(Rules::default());
        let _ = images.open_view(
            0,
            ViewKind::Main,
            Projection::default(),
            CameraPlace::default(),
        );
        images.settle();
        let intake = images.consumer(0);
        // The conductor has a thread of its own, as in a host.
        let (taken, lent) = l2_common::within(move || {
            let (mut play, _) = play(DRAWN);
            let consumer = intake(play.channels, play.track);
            let _lease = play.inscribe(Box::new(consumer));
            play.steps(32);
            let read = |count: &AtomicU32| count.load(Ordering::Acquire);
            (read(&play.taken), read(&play.lent))
        });
        assert!(taken > 8, "{taken} slots taken");
        assert_eq!(lent, 0, "no slot lent for want of a package");
        images.with_scene(|scene| assert_eq!(scene.model.instances(), DRAWN));
    });
}

/// A scene made after the last step of its world says the complete publication asked for it once the
/// conductor took its consumer, comes back until then, and one step brings the whole world; the same
/// when it is published again, and nothing more at rest. Fault to see failing: the answer of the
/// conductor waited for by nobody, the scene empty until something else plays a step.
#[test]
fn a_scene_made_late_says_the_step_it_waits_for() {
    within_limit(|| {
        const DRAWN: u32 = 2;
        let mut images = Images::reference(Rules::default());
        let _ = images.open_view(
            0,
            ViewKind::Main,
            Projection::default(),
            CameraPlace::default(),
        );
        images.settle();
        // The track the frame loop gives first.
        let (mut drawn, scene, service) = images.output_and_scene(TrackId::MAIN);
        l2_common::within(move || {
            let (mut play, _) = play(DRAWN);
            assert_eq!(play.track, scene.world);
            let mut scenes = [scene];
            drawn.place.stage = Some(play.stage);
            let board = play.rig.conductor.output_board();
            play.steps(4);
            let mut said = 0;
            for _ in 0..2 {
                let again = drawn.inscribe(&board, play.channels, &mut scenes, &service);
                assert!(again, "the conductor has not answered");
                assert_eq!(scenes[0].publication_asked, said, "too early for a step");
                play.rig.settle(play.start);
                let again = drawn.inscribe(&board, play.channels, &mut scenes, &service);
                assert!(!again, "answered");
                assert_ne!(scenes[0].publication_asked, said, "a step brings the world");
                said = scenes[0].publication_asked;
                play.steps(2);
                let held = scenes[0].shared.scene.with(|scene| scene.model.instances());
                assert_eq!(held, Some(DRAWN));
                assert!(!drawn.inscribe(&board, play.channels, &mut scenes, &service));
                assert_eq!(scenes[0].publication_asked, said, "at rest");
                drawn.publish_again(scenes[0].world);
            }
        });
    });
}

/// An image lost before it feeds the scene, on a track that plays only the steps asked (paused): the
/// scene says one new number, which asks one step, not one per image lost; the steps lost after it
/// are said once an image feeds the scene, then nothing more at rest (request 250). Fault to see failing: no
/// number said, the scene left as it was until something else plays a step.
#[test]
fn a_scene_that_missed_steps_says_the_step_it_waits_for() {
    within_limit(|| {
        const DRAWN: u32 = 2;
        let mut images = Images::reference(Rules::default());
        let _ = images.open_view(
            0,
            ViewKind::Main,
            Projection::default(),
            CameraPlace::default(),
        );
        images.settle();
        let (mut drawn, scene, service) = images.output_and_scene(TrackId::MAIN);
        l2_common::within(move || {
            let (mut play, _) = play(DRAWN);
            let mut scenes = [scene];
            drawn.place.stage = Some(play.stage);
            let board = play.rig.conductor.output_board();
            let channels = play.channels;
            let mut served = |play: &mut Play| {
                play.rig.settle(play.start);
                let _ = drawn.inscribe(&board, channels, &mut scenes, &service);
                let held = scenes[0].shared.scene.with(|scene| scene.model.instances());
                (scenes[0].publication_asked, held)
            };
            play.steps(4);
            let _ = served(&mut play);
            let (inscribed, _) = served(&mut play);
            assert_ne!(inscribed, 0, "inscribed");
            play.steps(2);
            assert_eq!(served(&mut play), (inscribed, Some(DRAWN)));

            play.fails.store(true, Ordering::Release);
            play.steps(1);
            let (lost, _) = served(&mut play);
            assert_ne!(lost, inscribed, "the image lost its steps");
            assert_eq!(served(&mut play).0, lost, "said once");
            // The step asked is lost too: nothing more, or a paused track would never rest.
            play.steps(1);
            assert_eq!(served(&mut play).0, lost, "an image that always fails");

            play.fails.store(false, Ordering::Release);
            play.steps(1);
            let (fed, held) = served(&mut play);
            assert_ne!(fed, lost, "the step lost after is said");
            assert_eq!(held, Some(DRAWN));
            play.steps(2);
            assert_eq!(served(&mut play), (fed, Some(DRAWN)), "at rest");
        });
    });
}

/// Moves every drawn entity, at every step.
#[system(module = "render", always)]
fn move_all(mut rows: Query<'_, (&RenderedMesh, &mut Placement)>) -> Result<(), EcsError> {
    rows.for_each_chunk(|view| {
        let (meshes, mut placements) = view.split();
        placements.write_tracked_with(meshes, |placement, _| {
            let [x, y, z] = placement.position.to_array();
            Placement {
                position: WorldPosition::from_array([x, y + 1.0, z]),
                ..*placement
            }
        });
    })
}

/// The lot of a track, in an input.
fn lot_in(input: &mut dyn RunInput) -> &mut TrackLot {
    input
        .as_any_mut()
        .downcast_mut()
        .unwrap_or_else(|| panic!("the input of a lot of steps"))
}

/// The step of an image, on the thread of the test: ten thousand rows moved, a thousand given a
/// mesh and as many that lose it, extracted and published, allocate nothing once the lanes have
/// their room. The rest of the image is counted by `image_allocates_nothing_once_warm`. Fault to
/// see failing: the values of a row gathered in a list of their own.
#[test]
fn extraction_allocates_nothing_once_warm() {
    within_limit(|| {
        const MOVED: usize = 10_000;
        const ADDED: usize = 1_000;
        // Fixed (test): the lots that give each block of rows the room of its lanes.
        const WARM: u64 = 12;
        const COUNTED: u64 = 4;
        let count = t3dd_base::saturated_u32;
        let (mut world, entities) = world_of_meshes(count(MOVED), count(ADDED));
        serve_rows(&mut world);
        let mesh = world
            .types()
            .key_of::<RenderedMesh>()
            .unwrap_or_else(|| panic!("the component of the render"));
        // Two groups that have a mesh in turn: the world is as large at every step.
        let first = &entities[MOVED - ADDED..MOVED];
        let second = &entities[MOVED..];

        let scheduler =
            start_without_workers(&one_level_machine(TEST_CORES), Box::new(NativeThreads))
                .unwrap_or_else(|error| panic!("a scheduler: {error}"));
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
            .unwrap_or_else(|error| panic!("the thread of the test: {error}"));
        let keep = Arc::new(KeptRuns::new(NonZeroUsize::MIN));
        let port = scheduler
            .register_port(Arc::clone(&keep) as Arc<dyn CompletionPort>)
            .unwrap_or_else(|error| panic!("a port: {error}"));
        let board = OutputBoard::new(
            WakeHandle::of_current_thread(),
            MonotonicClock::start(),
            0,
            &OutputBoardSettings::default(),
        );
        let channels = scene_channels(&board);
        let compiled = StepTemplate::ordinary()
            .with_channels(board.clone())
            .assemble(
                &StepTarget::of(&world),
                &[
                    StepSystem::core(&MOVE_ALL),
                    StepSystem::core(&EXTRACT_RENDERED_MESHES),
                ],
            )
            .unwrap_or_else(|error| panic!("the graph of the step: {error}"))
            .compile(&scheduler, None)
            .unwrap_or_else(|error| panic!("the step compiled: {error}"));
        let bound = compiled
            .bind(&mut world)
            .unwrap_or_else(|refused| panic!("the step bound: {}", refused.error));
        let slot = scheduler
            .reserve_graph_slot()
            .unwrap_or_else(|error| panic!("a slot: {error}"));
        assert!(scheduler.install_graph(slot, bound).is_ok());
        let mut base = VersionBase(world.version().0);
        let lot = publishing_lot(world).unwrap_or_else(|error| panic!("a lot: {error}"));
        let mut input: Box<dyn RunInput> = Box::new(lot);
        for round in 0..WARM + COUNTED {
            let lot = lot_in(&mut *input);
            let (gone, born) = if round % 2 == 0 {
                (first, second)
            } else {
                (second, first)
            };
            for (gone, born) in gone.iter().zip(born) {
                assert_eq!(lot.world.remove_now(*gone, mesh), Ok(()));
                let changed = lot.world.insert_now(*born, RenderedMesh::default());
                assert_eq!(changed, Ok(()));
            }
            serve_rows(&mut lot.world);
            arm(lot, TickIndex(round), 1);
            let mut back = None;
            let made = allocations_of!(|| {
                back = Some(played_lot(
                    &mut me,
                    (port, &keep),
                    (slot, Band::Frame, base),
                    input,
                    TEST_WAIT_LIMIT,
                ));
            });
            let back = match back {
                Some(Ok(back)) => back,
                Some(Err(error)) => panic!("{error}"),
                None => panic!("the lot was played"),
            };
            assert!(
                matches!(back.outcome, RunOutcome::Done),
                "{:?}",
                back.outcome
            );
            base = back.report.version_base_end;
            input = back.input;
            if round < WARM {
                continue;
            }
            assert_eq!(made, 0, "round {round}");
            let published = lot_in(&mut *input).slot.as_ref();
            let published = published.unwrap_or_else(|| panic!("the slot of the lot"));
            let (mut added, mut moved) = (0, 0);
            for step in published.steps() {
                let lanes = published.publication().channels();
                let lanes = lanes.of_step(channels.added, step.rank);
                added += lanes.blocks.iter().map(|lane| lane.len()).sum::<usize>();
                moved += step.transforms.iter().map(|lane| lane.len()).sum::<usize>();
            }
            assert_eq!(added, ADDED);
            assert!(moved >= MOVED, "{moved} moved");
        }
    });
}

/// A camera put elsewhere by hand asks an image of a stage nothing else would draw again, and the
/// same place again asks none. Fault to see failing: a camera that moves in a view at rest.
#[test]
fn a_camera_put_elsewhere_asks_an_image() {
    l2_common::within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let (_, stage) = rig.add_image_stage(name_key("render_hand"), STAGE_HZ, start);
        let board = Arc::new(ViewBoard::new());
        board.ask_images_by(|| rig.conductor.image_requests());
        let view = ViewOutputId::from_raw(RawHandle::new(0, NonZeroU32::MIN));
        let mut hand = HeldCamera::new(view, board);
        let mut period = 0;
        let mut images_of = |rig: &mut Rig| {
            let before = l2_common::images_made(rig, stage);
            // Fixed (test): enough periods for an image asked to come.
            for _ in 0..4 {
                period += 1;
                rig.settle(
                    start
                        .saturating_add(NanoDuration(period * NS_PER_SECOND / u64::from(STAGE_HZ))),
                );
            }
            l2_common::images_made(rig, stage) - before
        };
        let _ = images_of(&mut rig);
        assert_eq!(images_of(&mut rig), 0, "nothing new");
        let place = CameraPlace::new(WorldPosition::from_array([1.0, 2.0, 3.0]), Quat::IDENTITY);
        assert!(hand.place(place));
        assert_eq!(images_of(&mut rig), 1, "one image");
        assert!(!hand.place(place));
        assert_eq!(images_of(&mut rig), 0, "the same place");
    });
}
