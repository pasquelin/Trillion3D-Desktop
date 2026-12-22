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

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{name_key, within_limit};
use t3dd_base::{FrameIndex, Nanos, TrackId};
use t3dd_ecs::spatial::{GlobalPlacement, Placement, SPATIAL_RESOURCES};
use t3dd_ecs::{Component as _, EntityHandle, ReflectedValues, TypeRegistry, World, system};
use t3dd_frame::conductor::{ConsumerLease, ConsumerState, FrameSettings, OutputRedraw};
use t3dd_frame::publish::{
    ChannelRanks, ConsumerKey, ConsumerReserve, ConsumerTracks, ConsumerWants, DISPLAY_SET_TYPES,
    SlotConsumer, SlotFeed, TransformRecord,
};
use t3dd_frame::settings::PUBLISH_SETS;
use t3dd_frame::step::{STEP_RESOURCES, StepSystem, StepTemplate};
use t3dd_math::WorldPosition;
use t3dd_module::ModuleDefinition as _;
use t3dd_settings::SettingSetDecl;
use t3dd_tasks::ExclusiveOutcome;

use super::MODULE_NAME;
use super::rig::{Rig as Images, Rules};
use crate::component::{DrawFlags, LodChoice, MeshShape, MeshSource, RenderedMesh};
use crate::l2_common::settings::TrialSettings;
use crate::l2_common::{self, Rig, TestStage, graph_of};
use crate::scene::delta::DeltaKind;
use crate::scene::extract::{AddedPlacements, DrawDeltas, EXTRACT_RENDERED_MESHES, PublishedRows};
use crate::scene::intake::SceneChannels;
use crate::shaders::generated::DrawDelta;
use crate::view::camera::{CameraPlace, Projection};
use crate::view::desc::ViewKind;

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

/// A world of `drawn` entities drawn and one that is not, the extraction in its steps.
fn play(drawn: u32) -> (Play, Vec<EntityHandle>) {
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
    let entities = (0..=drawn)
        .map(|rank| born(&mut world, rank, rank < drawn))
        .collect();

    let mut rig = Rig::new(2, &FrameSettings::default());
    let service = trial::idle(&rig);
    let board = rig.conductor.output_board();
    let channels = board.channels();
    let declared = channels
        .declare_value::<DrawDeltas>(MODULE_NAME)
        .and_then(|deltas| {
            let added = channels.declare_value::<AddedPlacements>(MODULE_NAME)?;
            Ok(SceneChannels { deltas, added })
        });
    let channels = declared.unwrap_or_else(|error| panic!("the channels of the scene: {error}"));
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
    let graph = graph_of(&rig.scheduler, "render.image", move |_, input| {
        let image = l2_common::image(input);
        image.apply_settings();
        let instant = image.place_image();
        let report = image.feed_consumers(instant);
        let [taken, lent] = &counts;
        taken.fetch_add(report.slots_taken, Ordering::AcqRel);
        lent.fetch_add(report.lent, Ordering::AcqRel);
        Ok(ExclusiveOutcome::Finish)
    });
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
        let key = world.types().key_of::<RenderedMesh>();
        let tolerance = world.spatial_rules().unwrap_or_default().shear_tolerance;
        match world.resource_mut::<PublishedRows>() {
            Ok(mut rows) => rows.serve(key, tolerance),
            Err(error) => panic!("the rows published: {error}"),
        }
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
