//! The consumers of the slots
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
//! A55.2 and 3): what a module inscribed on a stage receives at each image, without
//! waiting, without allocating, without a record copied; the packages it holds until it gives them
//! back; a reserve short that lends; one taking per key; a consumer added late that receives a
//! complete publication; the channel presented late; the lease that takes the consumer out; what
//! `frame.consumer.list` says.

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

#[path = "slot_consumers/clock_modes.rs"]
mod clock_modes;
#[path = "slot_consumers/jump.rs"]
mod jump;

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use t3dd_base::test_support::allocations_of;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{Lift, held_while, name_key};
use t3dd_base::{FrameIndex, ModuleName, NanoDuration, Nanos, Rate, TrackId};
use t3dd_command::test_support::{result_at_once, result_now, test_registry};
use t3dd_ecs::query::RowsChanged;
use t3dd_ecs::spatial::{GlobalPlacement, Placement, SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_ecs::{
    Component, ComponentSet, EcsError, EcsRules, EntityHandle, Query, ReflectedValues,
    ResourceRead, StructureKind, TypeRegistry, World, component_set, system,
};
use t3dd_frame::clock::SimClock;
use t3dd_frame::commands::{
    ChannelList, ConsumerList, FRAME_SET, FrameHistoryReadCommand, HistoryPage, StatusBoard,
};
use t3dd_frame::conductor::{
    ConsumerLease, ConsumerState, FrameSettings, ImageReport, ImageRequest, OutputBoardDoor,
    OutputId, OutputRedraw, OutputStage, ServiceBundle, ServiceDemand, ServiceSource, TrackRemoval,
};
use t3dd_frame::interp::DisplayInstant;
use t3dd_frame::publish::{
    ChannelOut, ChannelRanks, ChannelValue, ConsumerKey, ConsumerReserve, ConsumerTracks,
    ConsumerWants, DISPLAY_SET_TYPES, PublishChannel, PublishSince, SlotConsumer, SlotFeed,
    StepLanes, TransformRecord, flags,
};
use t3dd_frame::settings::{
    FrameConsumerSettings, FrameInterpolationSettings, FramePublishSettings, OutputBoardSettings,
    PUBLISH_SETS,
};
use t3dd_frame::step::{STEP_RESOURCES, StepSystem, StepTemplate};
use t3dd_math::{Quat, Vec3, WorldPosition};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    PublishedCopies, ReplyOutcome, SettingSetDecl, SettingValue, SettingsBatch, VersionOut,
};
use t3dd_tasks::test_support::{bound, exclusive_node};
use t3dd_tasks::{Band, ExclusiveOutcome, GraphSpec, NodeOrigin, Scheduler, TaskTraits};

use l2_common::settings::TrialSettings;
use l2_common::{Rig, STEP_120, TestStage, graph_of, images_made, within, within_alone};
use t3dd_frame::commands::{FrameChannelListCommand, FrameConsumerListCommand};
use trial::{add_track_in, idle};

/// The step an entity jumps at, once, by `HOP_METRES` on the first axis.
#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "consumers_test.hop")]
struct Hop {
    at: u64,
}

/// The types of the jumps.
static HOP_TYPES: ComponentSet = component_set!(consumers_test: Hop);

/// How far an entity jumps, at its one step.
const HOP_METRES: f64 = 1_000.0;

/// The step of the first jump.
const FIRST_HOP: u64 = 4;

/// The entities that never move, beside those that jump.
const STILL: u32 = 32;

/// The module of the consumers of the tests.
const MODULE: ModuleName = ModuleName("consumers_test");

/// Moves each entity whose step has come by `HOP_METRES`, once.
#[system(module = "consumers_test", always)]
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

/// How far a gliding entity goes at each step, on the first axis.
const GLIDE_METRES: f64 = 0.5;

/// Moves each entity of the jumps by `GLIDE_METRES` at every step: a constant speed.
#[system(module = "consumers_test", always)]
fn glide(mut rows: Query<'_, (&Hop, &mut Placement)>) -> Result<(), EcsError> {
    rows.for_each_chunk(|view| {
        let (hops, mut placements) = view.split();
        placements.write_tracked_with(hops, |placement, _| {
            let [x, y, z] = placement.position.to_array();
            Placement {
                position: WorldPosition::from_array([x + GLIDE_METRES, y, z]),
                ..*placement
            }
        });
    })
}

/// What the writer of the channel of the tests says: the head of a step, a removal, or a row and
/// its first coordinate.
#[derive(Clone, Copy, PartialEq, Debug)]
struct RowSaid {
    kind: u32,
    index: u32,
    x: f64,
}

/// Fixed (test): the head of a step that publishes the changes after a version.
const HEAD_SINCE: u32 = 0;
/// Fixed (test): the head of a complete publication.
const HEAD_COMPLETE: u32 = 1;
/// Fixed (test): an entity destroyed.
const GONE: u32 = 2;
/// Fixed (test): a row whose global placement changed.
const ROW: u32 = 3;

/// The channel of the rows of the tests: one value a row, one a removal, one head of a step.
struct Rows;

impl ChannelValue for Rows {
    type Value = RowSaid;
    const NAME: t3dd_base::NameKey = match t3dd_base::NameKey::new("consumers_test_rows") {
        Ok(name) => name,
        Err(_) => panic!("the name of the channel of the tests"),
    };
    const ACCOUNT: &'static str = "consumers_test.rows";
    const MOST_PER_ROW: u32 = 1;
    const PER_REMOVAL: u32 = 1;
    const HEAD: u32 = 1;
}

/// Writes, in the phase `publish`, the head of each step (« complete » or not) and the removals in
/// its head case, then each row whose global placement changed since the cursor of the channels
/// in the case of its block, by run of rows: its index and its first coordinate.
#[system(module = "consumers_test", phase = "publish")]
fn write_rows(
    mut rows: Query<'_, &GlobalPlacement, RowsChanged<GlobalPlacement>>,
    since: PublishSince,
    mut out: ChannelOut<'_, Rows>,
) -> Result<(), EcsError> {
    let gone = out.removals();
    let mut read = Ok(());
    out.head(|fill| {
        let kind = if since.since().is_none() {
            HEAD_COMPLETE
        } else {
            HEAD_SINCE
        };
        fill.push(RowSaid {
            kind,
            index: 0,
            x: 0.0,
        });
        read = gone.read(&mut |record| {
            if record.kind() == StructureKind::Destroy {
                fill.push(RowSaid {
                    kind: GONE,
                    index: record.entity().raw().index(),
                    x: 0.0,
                });
            }
        });
    });
    read?;
    rows.for_each_run(|view| {
        let block = view.block();
        let entities = view.entities();
        let placed = view.split();
        out.fill(block, |fill| {
            for (entity, global) in entities.iter().zip(placed) {
                let [x, _, _] = global.position.to_array();
                fill.push(RowSaid {
                    kind: ROW,
                    index: entity.raw().index(),
                    x,
                });
            }
        });
    })
}

/// A world that publishes: `STILL` entities that never move, then `hops` entities that each jump
/// once, one per step from `FIRST_HOP`. The world, what it holds once every jump is played (the
/// first coordinate of each entity, by its index), and its entities.
fn scene(hops: u32) -> (World, BTreeMap<u32, f64>, Vec<EntityHandle>) {
    scene_under(&l2_common::facts::test_rules(), STILL, hops)
}

/// `scene`, the world under `rules`, with `still` entities that never move.
fn scene_under(
    rules: &EcsRules,
    still: u32,
    hops: u32,
) -> (World, BTreeMap<u32, f64>, Vec<EntityHandle>) {
    let mut types = TypeRegistry::new();
    types.declare(&SPATIAL_TYPES);
    types.declare_resources(&SPATIAL_RESOURCES);
    types.declare(&DISPLAY_SET_TYPES);
    types.declare(&HOP_TYPES);
    types.declare_resources(&STEP_RESOURCES);
    let mut world = l2_common::world_of(&types, rules);
    let sets: Vec<(&'static str, &'static SettingSetDecl)> =
        PUBLISH_SETS.iter().map(|&set| ("frame", set)).collect();
    let mut registry = TrialSettings::of(&sets);
    let copies = registry.track_born(TrackId::MAIN, "consumers_world");
    assert!(
        world
            .install_settings(copies, registry.decl_index())
            .is_ok()
    );
    let mut truth = BTreeMap::new();
    let mut entities = Vec::new();
    for rank in 0..still + hops {
        let x = f64::from(rank);
        let placed = Placement {
            position: WorldPosition::from_array([x, 0.0, 0.0]),
            ..Placement::default()
        };
        let global = GlobalPlacement::default();
        let hop = Hop {
            at: FIRST_HOP + u64::from(rank.saturating_sub(still)),
        };
        let made = if rank < still {
            world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &placed),
                (GlobalPlacement::DECL, &global),
            ]))
        } else {
            world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &placed),
                (GlobalPlacement::DECL, &global),
                (Hop::DECL, &hop),
            ]))
        };
        let Ok(entity) = made else {
            panic!("an entity of the scene");
        };
        let moved = if rank < still { x } else { x + HOP_METRES };
        truth.insert(entity.raw().index(), moved);
        entities.push(entity);
    }
    (world, truth, entities)
}

/// The systems of the scene.
fn systems() -> [StepSystem; 1] {
    [StepSystem::core(&HOP)]
}

/// A rig whose one track plays `world`, paused or not: the rig, the track, and the instant the
/// play starts at.
fn rig_of(world: World, paused: bool) -> (Rig, TrackId, Nanos) {
    rig_under(&FrameSettings::default(), world, paused)
}

/// `rig_of`, the conductor under `settings`.
fn rig_under(settings: &FrameSettings, world: World, paused: bool) -> (Rig, TrackId, Nanos) {
    rig_playing(settings, &systems(), world, paused)
}

/// `rig_under`, the track playing `systems`.
fn rig_playing(
    settings: &FrameSettings,
    systems: &[StepSystem],
    world: World,
    paused: bool,
) -> (Rig, TrackId, Nanos) {
    let mut rig = Rig::new(2, settings);
    let service = idle(&rig);
    let (track, _) = add_track_in(
        &mut rig,
        "consumers.track",
        StepTemplate::ordinary(),
        systems,
        paused,
        service,
        world,
    );
    let start = rig.conductor.time();
    (rig, track, start)
}

/// A rig of `workers` workers of frame whose one track plays `world` under `settings`, its jumps
/// and the writer of the channel of the rows, its template given the board of the conductor: the
/// rig, the track, the instant the play starts at, and the channel.
fn rig_with_channel(
    settings: &FrameSettings,
    workers: u32,
    world: World,
) -> (Rig, TrackId, Nanos, PublishChannel<RowSaid>) {
    let mut rig = Rig::new(workers, settings);
    let service = idle(&rig);
    let board = rig.conductor.output_board();
    let (track, _) = add_track_in(
        &mut rig,
        "consumers.track",
        StepTemplate::ordinary().with_channels(board.clone()),
        &[StepSystem::core(&HOP), StepSystem::core(&WRITE_ROWS)],
        false,
        service,
        world,
    );
    let Ok(channel) = board.channels().declare_value::<Rows>(MODULE) else {
        panic!("the channel of the rows");
    };
    let start = rig.conductor.time();
    (rig, track, start, channel)
}

/// What the image node of a stage of these tests does besides feeding its consumers.
#[derive(Default)]
struct StageProbe {
    /// The images drawn.
    images: AtomicU64,
    /// Whether the placing and the feeding are measured for their allocations.
    measure: AtomicBool,
    /// The allocations they made while measured.
    allocations: AtomicU64,
    /// The slots the feeding took into packages, all images together.
    taken: AtomicU64,
    /// The address of each lane of the transforms of the slots of each image, as the steps
    /// wrote them, read before the feeding.
    written: Mutex<Vec<usize>>,
    /// The records each image presents late.
    late: Mutex<Vec<u32>>,
    /// While set, the stage asks for no image.
    stalled: Arc<AtomicBool>,
    /// The channel of the rows whose lanes the slots hold before the feeding, when the probe
    /// watches it.
    channel: Mutex<Option<PublishChannel<RowSaid>>>,
    /// The address of each lane of that channel the slots of each image held, as the steps
    /// handed them over, read before the feeding.
    channel_written: Mutex<Vec<usize>>,
}

/// `add_stage_at`, at 120 images a second.
fn add_stage(
    rig: &mut Rig,
    name: &str,
    every_step: bool,
    rule: OutputRedraw,
    start: Nanos,
) -> (OutputId, u32, Arc<StageProbe>) {
    add_stage_at(rig, (name, 120), every_step, rule, start)
}

/// Adds a stage `name` at `hz` images a second, that shows every step or may skip, drawn by
/// `rule`, from `start`: its image applies its settings, presents late the records its probe
/// names, places its instant, then feeds its consumers. The stage, the generation of its place,
/// and its probe.
fn add_stage_at(
    rig: &mut Rig,
    (name, hz): (&str, u32),
    every_step: bool,
    rule: OutputRedraw,
    start: Nanos,
) -> (OutputId, u32, Arc<StageProbe>) {
    let probe = Arc::new(StageProbe::default());
    let seen = Arc::clone(&probe);
    let graph = graph_of(&rig.scheduler, "consumers.image", move |_, input| {
        let image = l2_common::image(input);
        image.apply_settings();
        if !seen.measure.load(Ordering::Acquire) {
            let mut written = seen.written.locked();
            let channel = *seen.channel.locked();
            let mut channel_written = seen.channel_written.locked();
            for slot in &image.taken {
                for step in slot.steps() {
                    written.extend(step.transforms.iter().map(|lane| lane.as_ptr().addr()));
                    if let Some(channel) = channel {
                        let lanes = slot.publication().channels().of_step(channel, step.rank);
                        channel_written.extend(lanes.lanes().map(|lane| lane.as_ptr().addr()));
                    }
                }
            }
            for &instance in seen.late.locked().iter() {
                image.late_mut().push(TransformRecord::new(
                    instance,
                    flags::LATE_MEMBER,
                    WorldPosition::from_array([f64::from(instance), 0.0, 0.0]),
                    Quat::IDENTITY,
                    Vec3::ONE,
                ));
            }
        }
        let report = if seen.measure.load(Ordering::Acquire) {
            let mut report = None;
            let counted = allocations_of!(|| {
                let instant = image.place_image();
                report = Some(image.feed_consumers(instant));
            });
            seen.allocations.fetch_add(counted, Ordering::AcqRel);
            report.unwrap_or_default()
        } else {
            let instant = image.place_image();
            image.feed_consumers(instant)
        };
        seen.taken
            .fetch_add(u64::from(report.slots_taken), Ordering::AcqRel);
        seen.images.fetch_add(1, Ordering::AcqRel);
        Ok(ExclusiveOutcome::Finish)
    });
    let mut stage = TestStage::new(graph, hz, start);
    stage.stalled = Arc::clone(&probe.stalled);
    stage.every_step = every_step;
    stage.rule = rule;
    stage.redraw = rule == OutputRedraw::Continuous;
    let (output, generation) = rig
        .try_add_stage(name_key(name), stage)
        .unwrap_or_else(|error| panic!("the stage was not added: {error}"));
    (output, generation, probe)
}

/// One slot as a consumer of the tests saw it.
#[derive(Clone, Debug, Default)]
struct SlotSeen {
    ticks: Vec<u64>,
    completes: Vec<bool>,
    already: bool,
    held: bool,
    lanes: Vec<usize>,
    /// The instance and the flags of each record of each step, in their order.
    records: Vec<Vec<(u32, u32)>>,
    /// What the channel of the rows said at each step: its head values, the values of its
    /// blocks, and the address of each of its lanes.
    heads: Vec<Vec<RowSaid>>,
    blocks: Vec<Vec<RowSaid>>,
    channel_lanes: Vec<usize>,
}

/// What a consumer of the tests saw.
#[derive(Default)]
struct Seen {
    /// The image of each call, in order.
    calls: Vec<u64>,
    /// The slots it was given.
    slots: Vec<SlotSeen>,
    /// The first coordinate of each entity, as its publications gave it.
    rows: BTreeMap<u32, f64>,
    /// The complete publications it applied.
    completes: u32,
    /// The length and the version of the channel presented late at each call.
    late: Vec<(usize, u64)>,
    /// The packages given back at each call, and those the consumer expected.
    given_back: Vec<(u32, u32)>,
    /// The first coordinate of each entity, as the channel of the rows gave it.
    channel_rows: BTreeMap<u32, f64>,
    /// The complete publications of the channel it applied.
    channel_completes: u32,
    /// The instant of each image.
    instants: Vec<DisplayInstant>,
    /// By step, its clock and where the first entity of the rows is at its end.
    poses: BTreeMap<u64, (SimClock, f64)>,
}

/// A consumer of the tests: it gives back the packages of the images `lag` images before the one
/// it receives, and records what it sees when `record`; otherwise it only counts its calls.
struct TestConsumer {
    wants: ConsumerWants,
    reserve: ConsumerReserve,
    /// The channel of the rows, when it takes it.
    channel: Option<PublishChannel<RowSaid>>,
    lag: Option<u64>,
    record: bool,
    seen: Arc<Mutex<Seen>>,
    calls: Arc<AtomicU64>,
    dropped: Arc<AtomicBool>,
    /// The slots taken at each image not given back yet, by image.
    held: BTreeMap<u64, u32>,
}

impl Drop for TestConsumer {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::Release);
    }
}

impl SlotConsumer for TestConsumer {
    fn wants(&self) -> &ConsumerWants {
        &self.wants
    }

    fn reserve(&mut self) -> &mut ConsumerReserve {
        &mut self.reserve
    }

    fn receive(&mut self, feed: &SlotFeed<'_>) {
        self.calls.fetch_add(1, Ordering::AcqRel);
        let image = feed.image.0;
        let given = self
            .lag
            .and_then(|lag| image.checked_sub(lag))
            .map(|through| self.reserve.release_through(FrameIndex(through)));
        if !self.record {
            for slot in feed.taken() {
                for step in slot.steps() {
                    let _ = slot.placements(step).len();
                    if let Some(channel) = self.channel {
                        let _ = slot.channel(channel, step).values().count();
                    }
                }
            }
            return;
        }
        let mut seen = self.seen.locked();
        seen.calls.push(image);
        seen.instants.push(feed.instant);
        seen.late.push((feed.late.len(), feed.late_version));
        if let (Some(given), Some(lag)) = (given, self.lag) {
            let through = image.saturating_sub(lag);
            let expected: u32 = self.held.range(..=through).map(|(_, count)| count).sum();
            self.held.retain(|&taken, _| taken > through);
            seen.given_back.push((given, expected));
        }
        let mut taken_here = 0;
        for slot in feed.taken() {
            let mut saw = SlotSeen {
                already: slot.already_taken(),
                held: slot.held(),
                ..SlotSeen::default()
            };
            if slot.held() {
                taken_here += 1;
            }
            for step in slot.steps() {
                saw.ticks.push(step.clock.tick.0);
                saw.completes.push(step.complete);
                if slot.already_taken() {
                    continue;
                }
                if step.complete {
                    seen.rows.clear();
                    seen.completes += 1;
                }
                let mut records = Vec::new();
                for lane in slot.placements(step) {
                    saw.lanes.push(lane.as_ptr().addr());
                    for record in lane.iter() {
                        records.push((record.instance, record.flags));
                        if record.has(flags::VANISHED) {
                            seen.rows.remove(&record.instance);
                        } else {
                            let [x, _, _] = record.position().to_array();
                            seen.rows.insert(record.instance, x);
                        }
                    }
                }
                saw.records.push(records);
                let first = seen.rows.values().next().copied();
                if let Some(x) = first {
                    seen.poses.insert(step.clock.tick.0, (step.clock, x));
                }
                if let Some(channel) = self.channel {
                    let lanes = slot.channel(channel, step);
                    apply_rows(&mut seen, lanes);
                    saw.channel_lanes
                        .extend(lanes.lanes().map(|lane| lane.as_ptr().addr()));
                    saw.heads.push(
                        lanes
                            .head
                            .iter()
                            .flat_map(|lane| lane.iter().copied())
                            .collect(),
                    );
                    saw.blocks.push(
                        lanes
                            .blocks
                            .iter()
                            .flat_map(|lane| lane.iter().copied())
                            .collect(),
                    );
                }
            }
            seen.slots.push(saw);
        }
        if taken_here > 0 {
            *self.held.entry(image).or_default() += taken_here;
        }
    }
}

/// Applies what the channel of the rows said at a step to what `seen` holds of it, as a consumer
/// that keeps the last state of each entity does: a complete publication replaces it, a removal
/// takes the entity out, a row gives its coordinate.
fn apply_rows(seen: &mut Seen, lanes: StepLanes<'_, RowSaid>) {
    for said in lanes.values() {
        match said.kind {
            HEAD_COMPLETE => {
                seen.channel_rows.clear();
                seen.channel_completes += 1;
            }
            GONE => {
                seen.channel_rows.remove(&said.index);
            }
            ROW => {
                seen.channel_rows.insert(said.index, said.x);
            }
            _ => {}
        }
    }
}

/// What a test keeps of a consumer it inscribed.
struct Inscribed {
    lease: ConsumerLease,
    seen: Arc<Mutex<Seen>>,
    calls: Arc<AtomicU64>,
    dropped: Arc<AtomicBool>,
}

impl Inscribed {
    /// What it saw.
    fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.seen.locked()
    }
}

/// The shape of a consumer of the tests.
#[derive(Clone, Copy)]
struct Shape {
    key: &'static str,
    placements: bool,
    images: u32,
    slots: u32,
    lag: Option<u64>,
    record: bool,
    /// A channel the consumer says it wants, which its reserve was not made for.
    odd_channel: Option<PublishChannel<u32>>,
    /// Two channels its reserve is made for in this order, which it wants in the other.
    two_channels: Option<(PublishChannel<u32>, PublishChannel<u32>)>,
    /// The channel of the rows, which it wants and its reserve is made for.
    rows: Option<PublishChannel<RowSaid>>,
}

impl Shape {
    /// A consumer of `key` that takes the lanes of the transforms of every track, its reserve
    /// for three images of two slots, which gives back the packages of two images before.
    const fn of(key: &'static str) -> Self {
        Self {
            key,
            placements: true,
            images: 3,
            slots: 2,
            lag: Some(2),
            record: true,
            odd_channel: None,
            two_channels: None,
            rows: None,
        }
    }

    /// A consumer of `key` that never gives a package back, its reserve for one image of one
    /// slot: short from the start.
    const fn never_given_back(key: &'static str) -> Self {
        Self {
            lag: None,
            images: 1,
            slots: 1,
            ..Self::of(key)
        }
    }

    /// The same, which takes the channel of the rows `rows` too.
    const fn with_rows(self, rows: PublishChannel<RowSaid>) -> Self {
        Self {
            rows: Some(rows),
            ..self
        }
    }
}

/// Adds the stage `consumers_view`, that shows every step, drawn by `rule`, from `start`, as
/// `add_stage` does.
fn add_consumers_view(
    rig: &mut Rig,
    rule: OutputRedraw,
    start: Nanos,
) -> (OutputId, u32, Arc<StageProbe>) {
    add_stage(rig, "consumers_view", true, rule, start)
}

/// Declares the channels `lights` and `bones` of `module` on the board of `rig`, in the account
/// `account`.
#[track_caller]
fn lights_and_bones(
    rig: &Rig,
    account: &'static str,
    module: ModuleName,
) -> (PublishChannel<u32>, PublishChannel<u32>) {
    let Ok(account) = t3dd_alloc::declare_account(account) else {
        panic!("an account");
    };
    let board = rig.conductor.output_board();
    let (Ok(lights), Ok(bones)) = (
        board
            .channels()
            .declare::<u32>(name_key("lights"), module, account),
        board
            .channels()
            .declare::<u32>(name_key("bones"), module, account),
    ) else {
        panic!("two channels");
    };
    (lights, bones)
}

/// Deposits a consumer of `shape` on the stage `output` of `generation`: its lease, and what it
/// sees.
fn deposit(rig: &Rig, output: OutputId, generation: u32, shape: Shape) -> Inscribed {
    let wants = ConsumerWants {
        key: ConsumerKey(name_key(shape.key)),
        module: MODULE,
        tracks: ConsumerTracks::All,
        placements: shape.placements,
        channels: ChannelRanks::new(),
    };
    let (Some(images), Some(slots)) = (NonZeroU32::new(shape.images), NonZeroU32::new(shape.slots))
    else {
        panic!("a reserve of images and slots");
    };
    let mut wants = wants;
    if let Some(rows) = shape.rows
        && wants.channels.push(rows).is_err()
    {
        panic!("room for the channel of the rows");
    }
    let mut made_for = wants;
    if let Some((first, second)) = shape.two_channels {
        // The reserve made for the two in one order, the consumer wanting them in the other.
        for (channels, order) in [
            (&mut made_for.channels, [first, second]),
            (&mut wants.channels, [second, first]),
        ] {
            for channel in order {
                if channels.push(channel).is_err() {
                    panic!("room for two channels");
                }
            }
        }
    }
    let mut reserve = ConsumerReserve::new(&made_for, images, slots)
        .unwrap_or_else(|error| panic!("a reserve: {error}"));
    if let Some(rows) = shape.rows {
        reserve
            .add_channel(rows)
            .unwrap_or_else(|error| panic!("the channel of the rows: {error}"));
    }
    if let Some((first, second)) = shape.two_channels {
        for channel in [first, second] {
            reserve
                .add_channel(channel)
                .unwrap_or_else(|error| panic!("a channel: {error}"));
        }
    }
    if let Some(channel) = shape.odd_channel
        && wants.channels.push(channel).is_err()
    {
        panic!("room for one channel");
    }
    let seen = Arc::new(Mutex::new(Seen::default()));
    let calls = Arc::new(AtomicU64::new(0));
    let dropped = Arc::new(AtomicBool::new(false));
    let consumer = TestConsumer {
        wants,
        reserve,
        channel: shape.rows,
        lag: shape.lag,
        record: shape.record,
        seen: Arc::clone(&seen),
        calls: Arc::clone(&calls),
        dropped: Arc::clone(&dropped),
        held: BTreeMap::new(),
    };
    let Ok(lease) =
        rig.conductor
            .output_board()
            .add_consumer(output, generation, Box::new(consumer))
    else {
        panic!("the board takes the consumer");
    };
    Inscribed {
        lease,
        seen,
        calls,
        dropped,
    }
}

/// Inscribes a consumer of `shape` on the stage `output` of `generation`, the conductor cycled at
/// `now` until it answers: added, or the test fails.
fn inscribe(
    rig: &mut Rig,
    output: OutputId,
    generation: u32,
    shape: Shape,
    now: Nanos,
) -> Inscribed {
    let mut inscribed = deposit(rig, output, generation, shape);
    rig.settle(now);
    assert_eq!(inscribed.lease.state(), ConsumerState::Added);
    inscribed
}

#[test]
fn consumer_receives_the_buffers_the_steps_wrote() {
    within(|| {
        let (world, _, _) = scene(16);
        let (mut rig, _, start) = rig_of(world, false);
        let (output, generation, probe) =
            add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        let consumer = inscribe(&mut rig, output, generation, Shape::of("scene"), start);
        trial::play(&mut rig, start, 0..24);
        let written = probe.written.locked().clone();
        let seen = consumer.seen();
        let received: Vec<usize> = seen
            .slots
            .iter()
            .flat_map(|slot| slot.lanes.iter().copied())
            .collect();
        assert!(!received.is_empty(), "the consumer received lanes");
        assert!(
            received.iter().all(|lane| written.contains(lane)),
            "every lane received is the buffer a step wrote, never a copy"
        );
        assert!(
            seen.slots.iter().all(|slot| slot.held),
            "every slot was taken"
        );
    });
}

#[test]
fn consumer_feed_allocates_nothing_once_warm() {
    within(|| {
        let (world, _, _) = scene(64);
        let (mut rig, _, start) = rig_of(world, false);
        let (output, generation, probe) =
            add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        let shape = Shape {
            record: false,
            ..Shape::of("scene")
        };
        let consumer = inscribe(&mut rig, output, generation, shape, start);
        // Warm: the packages went round once, the lanes of the slots have their room.
        trial::play(&mut rig, start, 0..24);
        probe.measure.store(true, Ordering::Release);
        let taken = probe.taken.load(Ordering::Acquire);
        let calls = consumer.calls.load(Ordering::Acquire);
        trial::play(&mut rig, start, 24..60);
        assert!(
            consumer.calls.load(Ordering::Acquire) > calls,
            "fed while measured"
        );
        assert!(
            probe.taken.load(Ordering::Acquire) > taken,
            "slots taken while measured"
        );
        assert_eq!(probe.allocations.load(Ordering::Acquire), 0);
    });
}

/// Fixed (format): the account of the cases, the lanes and the spares of the publication, and
/// that of the lanes the consumers' packages are given
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md` `010-reglages.md` A71).
const PUBLICATION_ACCOUNTS: [&str; 2] = ["frame.publish", "frame.consumer_lanes"];

/// Fixed (format): what node S5 writes in the journal when it trims a track.
const TRIM_SAID: &str = "by its free slots";

/// Waits until the background freed all it was handed: a buffer given up is counted until then, and
/// a task that frees several gives them back one by one.
fn freed_apart(scheduler: &Scheduler) {
    l2_common::wait_for("the memory given up freed", || {
        scheduler.status().pool_in_use == 0
    });
}

/// The blocks and the bytes each account of `PUBLICATION_ACCOUNTS` holds, once nothing given up is
/// left to free.
fn publication_memory(scheduler: &Scheduler) -> Vec<(u64, u64)> {
    freed_apart(scheduler);
    PUBLICATION_ACCOUNTS
        .iter()
        .map(|&name| match t3dd_alloc::declare_account(name) {
            Ok(account) => {
                let stats = account.stats();
                (stats.blocks, stats.reserved_bytes)
            }
            Err(error) => panic!("the account {name}: {error}"),
        })
        .collect()
}

/// The memory of the publication is read once the background freed all it was handed, never between
/// two buffers of one task: the task gives a large one back, then keeps a small one a while.
#[test]
fn the_memory_is_never_read_between_two_buffers_freed() {
    /// Fixed (test): the bytes of the two buffers.
    const LARGE: usize = 1 << 20;
    const SMALL: usize = 1 << 10;
    /// Fixed (test): how long the small one stays, far past the time of one reading. A slower
    /// machine never makes this test fail: it only waits.
    const KEPT: core::time::Duration = core::time::Duration::from_millis(50);
    within_alone(|| {
        let rig = Rig::new(2, &FrameSettings::default());
        let Ok(account) = t3dd_alloc::declare_account(PUBLICATION_ACCOUNTS[0]) else {
            panic!("the account of the publication");
        };
        let before = publication_memory(&rig.scheduler);
        account.block_taken(LARGE);
        account.block_taken(SMALL);
        let (said, large_freed) = std::sync::mpsc::channel();
        let posted = rig.scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(move |_context| {
                account.block_given_back(LARGE);
                let _ = said.send(());
                std::thread::sleep(KEPT);
                account.block_given_back(SMALL);
            }),
        );
        assert!(posted.is_ok(), "the task of the background");
        assert!(large_freed.recv().is_ok(), "the large one freed");
        assert_eq!(publication_memory(&rig.scheduler), before);
    });
}

/// A trim of the lot of service in the middle of the play brings the reserve of the publication
/// down off the steps (node S5): the steps and the images after it make, free and resize no
/// buffer of the publication nor of the consumers
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md` `010-reglages.md` A71),
/// the count of the records published varying from step to step; with a consumer that takes
/// the slots, and without one, whose slots the trim brings down to their need.
#[test]
fn the_steps_after_a_trim_make_no_buffer() {
    for consumed in [false, true] {
        within_alone(move || after_a_trim(consumed));
    }
}

/// Fixed (test): the least entities born at a step of `play_varying`, and how many more a step
/// may bear: the records a step publishes (its births, the disappearances of the births of the
/// step before, and the sixteen movers at most) vary from step to step within one power of two,
/// from 2 × 34 = 68 past 64 to 2 × 53 + 16 = 122 under 128, so that the room a trim leaves (the
/// power of two above the need of the last lots) holds every step after it, whatever the slots
/// the trim measured.
const BORN_LEAST: u64 = 34;
const BORN_SPREAD: u64 = 20;

/// Plays `steps` of `track` from `start`, one at a time, the entities born at the step before
/// destroyed and a count of them born at home before each, varying from step to step.
fn play_varying(
    rig: &mut Rig,
    track: TrackId,
    start: Nanos,
    steps: core::ops::Range<u64>,
    born: &mut Vec<EntityHandle>,
) {
    for step in steps {
        let world = &mut rig.home_lot(track).world;
        for entity in born.drain(..) {
            assert!(world.destroy_now(entity).is_ok());
        }
        for rank in 0..BORN_LEAST + step % BORN_SPREAD {
            let placed = Placement {
                position: WorldPosition::from_array([
                    0.0,
                    f64::from(u32::try_from(rank).unwrap_or(0)),
                    0.0,
                ]),
                ..Placement::default()
            };
            match world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &placed),
                (GlobalPlacement::DECL, &GlobalPlacement::default()),
            ])) {
                Ok(entity) => born.push(entity),
                Err(error) => panic!("an entity born: {error}"),
            }
        }
        trial::play(rig, start, step..step + 1);
    }
}

/// `the_steps_after_a_trim_make_no_buffer`, a consumer taking the slots when `consumed`.
fn after_a_trim(consumed: bool) {
    let (world, _, _) = scene(16);
    // The graph of service of a track, with its node S5.
    let mut rig = Rig::new(2, &FrameSettings::default());
    let service = trial::service_graph(&rig, t3dd_frame::service::ServiceTemplate::track());
    let (track, _) = add_track_in(
        &mut rig,
        "consumers.track",
        StepTemplate::ordinary(),
        &systems(),
        false,
        service,
        world,
    );
    let start = rig.conductor.time();
    let (output, generation, _probe) = add_stage(
        &mut rig,
        "consumers_view",
        true,
        OutputRedraw::WhileAwake,
        start,
    );
    let _consumer = consumed.then(|| {
        let shape = Shape {
            record: false,
            ..Shape::of("scene")
        };
        inscribe(&mut rig, output, generation, shape, start)
    });
    let mut born = Vec::new();
    play_varying(&mut rig, track, start, 0..24, &mut born);
    let trimmed = start.saturating_add(NanoDuration(24 * STEP_120));
    let said = l2_common::journal::journal_lines_after(0, t3dd_frame::CHANNEL, TRIM_SAID);
    let mut facade = l2_common::TrimOnce { track: Some(track) };
    let back = t3dd_base::test_support::until_within(
        t3dd_base::test_support::TEST_WAIT_LIMIT,
        core::time::Duration::ZERO,
        &mut || {
            l2_common::cycle_with(&mut rig.conductor, &rig.scheduler, &mut facade, trimmed);
            facade.track.is_none() && rig.conductor.in_flight() == 0
        },
    );
    assert!(back, "the lot of the trim came back");
    assert!(
        l2_common::journal::journal_lines_after(0, t3dd_frame::CHANNEL, TRIM_SAID) > said,
        "the lot of service trimmed"
    );
    let before = publication_memory(&rig.scheduler);
    play_varying(&mut rig, track, start, 25..85, &mut born);
    assert_eq!(
        publication_memory(&rig.scheduler),
        before,
        "a buffer made, freed or resized after the trim, consumed: {consumed}"
    );
}

/// Fixed (test): the window of the watch of a peak in these tests, in milliseconds: twelve steps
/// at 120 steps a second; and the fewest bytes it gives back, under what their peaks take.
const PEAK_WINDOW_MS: u64 = 100;
const PEAK_WINDOW_STEPS: u64 = 12;
const PEAK_MIN_BYTES: u64 = 64 * 1_024;

/// Fixed (test): fewest bytes between what the track keeps after its peak and what one slot holds
/// of that peak.
const PEAK_LEFT_BYTES: u64 = 256 * 1_024;

/// Fixed (test): the entities of the crowd, published whole by the opening of the scene and by each
/// surge, and those that move at every step after.
const CROWD: u32 = 4_000;
const MOVERS: u32 = 8;

/// Fixed (test): the least a peak given back divides the memory of the publication by.
const PEAK_GIVES: u64 = 10;

/// The steps an entity of the crowd moves at: one in `every`, from `first`.
#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "consumers_test.surge")]
struct Surge {
    first: u64,
    every: u64,
}

/// The types of the surges.
static SURGE_TYPES: ComponentSet = component_set!(consumers_test: Surge);

/// Moves each entity at the steps its surge names.
#[system(module = "consumers_test", always)]
fn surge(
    clock: ResourceRead<'_, SimClock>,
    mut rows: Query<'_, (&Surge, &mut Placement)>,
) -> Result<(), EcsError> {
    let tick = clock.tick.0;
    rows.for_each_chunk(|view| {
        let (surges, mut placements) = view.split();
        placements.write_tracked_with(surges, |placement, surge| {
            let moves = tick
                .checked_sub(surge.first)
                .is_some_and(|since| since.is_multiple_of(surge.every));
            if !moves {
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

/// A world of a crowd that moves as `crowd` says and of `movers` entities that move at each step,
/// its window of the watch of a peak `window`, none when `None`, for `least` bytes at least.
fn crowded_world(crowd: Surge, movers: u32, (window, least): (Option<u64>, u64)) -> World {
    let mut types = TypeRegistry::new();
    types.declare(&SPATIAL_TYPES);
    types.declare_resources(&SPATIAL_RESOURCES);
    types.declare(&DISPLAY_SET_TYPES);
    types.declare(&SURGE_TYPES);
    types.declare_resources(&STEP_RESOURCES);
    let mut world = l2_common::world_of(&types, &l2_common::facts::test_rules());
    let sets: Vec<(&'static str, &'static SettingSetDecl)> =
        PUBLISH_SETS.iter().map(|&set| ("frame", set)).collect();
    let mut registry = TrialSettings::of(&sets);
    for (name, value) in [
        (
            FramePublishSettings::PEAK_RELEASE_MS_NAME,
            window.map_or(SettingValue::Empty, SettingValue::Unsigned),
        ),
        (
            FramePublishSettings::PEAK_RELEASE_MIN_BYTES_NAME,
            SettingValue::Unsigned(least),
        ),
    ] {
        // No world is born yet: the write makes no version, and the copies of the birth hold it.
        let _ = registry.apply_with(|_, _| {
            let value = t3dd_settings::EntryValue::Value(value);
            t3dd_settings::test_support::named_write(t3dd_settings::Source::User, name, value)
        });
    }
    let copies = registry.track_born(TrackId::MAIN, "consumers_world");
    assert!(
        world
            .install_settings(copies, registry.decl_index())
            .is_ok()
    );
    for rank in 0..CROWD + movers {
        let placed = Placement {
            position: WorldPosition::from_array([f64::from(rank), 0.0, 0.0]),
            ..Placement::default()
        };
        let surge = if rank < CROWD {
            crowd
        } else {
            Surge { first: 0, every: 1 }
        };
        let made = world.create_now(&mut ReflectedValues(&[
            (Placement::DECL, &placed),
            (GlobalPlacement::DECL, &GlobalPlacement::default()),
            (Surge::DECL, &surge),
        ]));
        assert!(made.is_ok(), "an entity of the crowd");
    }
    world
}

/// A play of a crowded world: its rig, its track, the channel of its rows, and where it is.
struct Crowded {
    rig: Rig,
    track: TrackId,
    rows: PublishChannel<RowSaid>,
    start: Nanos,
    step: u64,
}

impl Crowded {
    /// The rig whose track plays `crowded_world` with `systems`, its service reaching node S5.
    fn new(crowd: Surge, movers: u32, watch: (Option<u64>, u64), systems: &[StepSystem]) -> Self {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let service = trial::service_graph(&rig, t3dd_frame::service::ServiceTemplate::track());
        let board = rig.conductor.output_board();
        let (track, _) = add_track_in(
            &mut rig,
            "consumers.track",
            StepTemplate::ordinary().with_channels(board.clone()),
            systems,
            false,
            service,
            crowded_world(crowd, movers, watch),
        );
        let Ok(rows) = board.channels().declare_value::<Rows>(MODULE) else {
            panic!("the channel of the rows");
        };
        let start = rig.conductor.time();
        Self {
            rig,
            track,
            rows,
            start,
            step: 0,
        }
    }

    /// `new` for a crowd, movers, and a window of `PEAK_WINDOW_MS`.
    fn watched(crowd: Surge) -> Self {
        Self::watched_from(crowd, PEAK_MIN_BYTES)
    }

    /// `watched`, for `least` bytes at least.
    fn watched_from(crowd: Surge, least: u64) -> Self {
        let systems = [StepSystem::core(&SURGE), StepSystem::core(&WRITE_ROWS)];
        Self::new(crowd, MOVERS, (Some(PEAK_WINDOW_MS), least), &systems)
    }

    /// Plays `steps` steps one at a time; the most bytes the publication held after one.
    fn play(&mut self, steps: u64) -> u64 {
        let mut most = 0;
        for _ in 0..steps {
            trial::play(&mut self.rig, self.start, self.step..self.step + 1);
            self.step += 1;
            most = most.max(self.held());
        }
        most
    }

    /// `bytes_held` of its rig.
    fn held(&self) -> u64 {
        bytes_held(&self.rig.scheduler)
    }

    /// `publication_memory` of its rig.
    fn memory(&self) -> Vec<(u64, u64)> {
        publication_memory(&self.rig.scheduler)
    }

    /// The lots of service its track ran.
    fn served(&self) -> u64 {
        l2_common::service_lots(&self.rig, self.track)
    }
}

/// The bytes the publication, the lanes given to the consumers and the channel of the rows hold, once
/// nothing given up is left to free.
fn bytes_held(scheduler: &Scheduler) -> u64 {
    let placed: u64 = publication_memory(scheduler)
        .iter()
        .map(|&(_, bytes)| bytes)
        .sum();
    match t3dd_alloc::declare_account(Rows::ACCOUNT) {
        Ok(account) => placed + account.stats().reserved_bytes,
        Err(error) => panic!("the account of the rows: {error}"),
    }
}

/// The bytes the publication holds before its peak went back, and after.
fn said(case: &str, before: u64, after: u64) {
    eprintln!("{case}: {before} bytes before, {after} after");
}

/// A crowd that never moves after the opening of the scene.
const NEVER_AGAIN: Surge = Surge {
    first: u64::MAX,
    every: 1,
};

/// The opening of a scene publishes its whole world in one step: once the steps publish well less
/// for a window, a lot of service nobody asked gives the memory back, off the steps; the steps under
/// the room it leaves make no buffer; with a consumer, whose packages follow, and without.
#[test]
fn the_memory_of_a_peak_goes_back_by_itself() {
    for consumed in [false, true] {
        within_alone(move || {
            let mut crowded = Crowded::watched(NEVER_AGAIN);
            let start = crowded.start;
            let (output, generation, _probe) =
                add_consumers_view(&mut crowded.rig, OutputRedraw::WhileAwake, start);
            let shape = Shape {
                record: false,
                ..Shape::of("scene").with_rows(crowded.rows)
            };
            let _consumer =
                consumed.then(|| inscribe(&mut crowded.rig, output, generation, shape, start));
            let peak = crowded.play(PEAK_WINDOW_STEPS - 2);
            assert_eq!(crowded.served(), 0, "never before a whole window");
            assert_eq!(crowded.held(), peak, "kept for a window");
            crowded.play(6 * PEAK_WINDOW_STEPS);
            let after = crowded.held();
            said("a peak gone", peak, after);
            assert!(after * PEAK_GIVES < peak, "a peak given back");
            let (served, memory) = (crowded.served(), crowded.memory());
            crowded.play(6 * PEAK_WINDOW_STEPS);
            assert_eq!(crowded.served(), served, "no trim asked again at rest");
            assert_eq!(crowded.memory(), memory, "no buffer made by the steps");
        });
    }
}

/// A load that rises and falls within a window keeps its memory: no trim at any of its troughs,
/// no buffer made by any of its peaks.
#[test]
fn a_load_that_comes_back_keeps_its_memory() {
    within_alone(|| {
        let mut crowded = Crowded::watched(Surge {
            first: 0,
            every: PEAK_WINDOW_STEPS - 4,
        });
        crowded.play(2 * PEAK_WINDOW_STEPS);
        let memory = crowded.memory();
        crowded.play(10 * PEAK_WINDOW_STEPS);
        assert_eq!(crowded.served(), 0, "no trim at a trough");
        assert_eq!(crowded.memory(), memory, "no buffer made nor freed");
    });
}

/// A peak that comes back after its memory went back takes it again once: the steps of the same
/// size after it, within a window, make nothing.
#[test]
fn a_peak_that_comes_back_takes_its_memory_once() {
    within_alone(|| {
        let back = 8 * PEAK_WINDOW_STEPS;
        let mut crowded = Crowded::watched(Surge {
            first: back,
            every: 2,
        });
        let peak = crowded.play(back - 2);
        let small = crowded.held();
        assert!(small * PEAK_GIVES < peak, "the opening given back");
        crowded.play(6);
        let memory = crowded.memory();
        assert!(crowded.held() > small * PEAK_GIVES, "taken again");
        crowded.play(4 * PEAK_WINDOW_STEPS);
        assert_eq!(crowded.memory(), memory, "once");
    });
}

/// A slot out at the trim, its image late, comes back with the lanes of the peak: they go back at
/// the next window, though no step comes near the peak any more.
#[test]
fn a_slot_out_at_the_trim_gives_its_peak_back_later() {
    // So too when the track keeps too little after its trim for another window.
    for least in [PEAK_MIN_BYTES, PEAK_LEFT_BYTES] {
        within_alone(move || {
            let mut crowded = Crowded::watched_from(NEVER_AGAIN, least);
            let start = crowded.start;
            let (_, _, probe) =
                add_consumers_view(&mut crowded.rig, OutputRedraw::WhileAwake, start);
            probe.stalled.store(true, Ordering::Release);
            let peak = crowded.play(2);
            // The stage reads nothing: the slot of the peak waits, full, while the trim runs.
            crowded.play(2 * PEAK_WINDOW_STEPS);
            let trimmed = crowded.held();
            assert!(trimmed * 2 < peak, "trimmed but the slot out");
            assert!(
                trimmed * PEAK_GIVES > peak / 4,
                "the slot out keeps its lanes"
            );
            probe.stalled.store(false, Ordering::Release);
            crowded.play(6 * PEAK_WINDOW_STEPS);
            let after = crowded.held();
            said("a slot out at the trim", trimmed, after);
            assert!(after * 4 < trimmed, "the slot out given back");
        });
    }
}

/// A scene where nothing moves any more: its track sleeps, the loop has nothing to wake for, and
/// yet its next deadline is the end of the window, where the memory goes back; then none.
#[test]
fn a_scene_at_rest_gives_its_opening_back() {
    within_alone(|| {
        let mut crowded = Crowded::new(NEVER_AGAIN, 0, (Some(PEAK_WINDOW_MS), PEAK_MIN_BYTES), &[]);
        let peak = crowded.play(4);
        let (track, start) = (crowded.track, crowded.start);
        assert!(
            matches!(
                crowded.rig.track_state(track),
                t3dd_frame::track::TrackState::Asleep { .. }
            ),
            "asleep"
        );
        let now = start.saturating_add(NanoDuration(4 * STEP_120));
        let wakes = crowded.rig.cycle(now).deadline;
        let Some(wakes) = wakes else {
            panic!("a deadline for the memory of the opening");
        };
        assert!(wakes <= now.saturating_add(NanoDuration::from_millis(PEAK_WINDOW_MS)));
        crowded.rig.settle(wakes);
        let after = crowded.held();
        said("a scene at rest", peak, after);
        assert!(after * 4 < peak, "a scene at rest given back");
        assert_eq!(crowded.served(), 1);
        assert_eq!(crowded.rig.cycle(wakes).deadline, None, "nothing more");
    });
}

/// A small scene at rest: what it keeps is under the fewest bytes worth a lot of service, and the
/// loop has no deadline at all, not even the end of one window.
#[test]
fn a_small_scene_at_rest_wakes_nothing() {
    within_alone(|| {
        let watch = (Some(PEAK_WINDOW_MS), u64::from(u32::MAX) / 4 + 1);
        let mut crowded = Crowded::new(NEVER_AGAIN, 0, watch, &[]);
        crowded.play(4);
        let now = crowded.start.saturating_add(NanoDuration(4 * STEP_120));
        assert_eq!(crowded.rig.cycle(now).deadline, None);
    });
}

/// A facade that asks the removal of one track, and nothing else.
struct RemoveOnce {
    asked: Option<TrackId>,
    removed: bool,
}

impl ServiceSource for RemoveOnce {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        if track == TrackId::MAIN && self.asked.is_some() {
            ServiceDemand::TRACKS
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        let mut bundle = ServiceBundle::new(track, demand);
        bundle
            .removals
            .extend(self.asked.take().map(TrackRemoval::new));
        bundle
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}

    fn track_removed(&mut self, _track: TrackId) {
        self.removed = true;
    }
}

/// A consumer of every track keeps no memory for a track removed, though that track never trimmed:
/// its packages come down to what the others ask.
#[test]
fn a_track_removed_leaves_nothing_to_the_consumers() {
    within_alone(|| {
        let (mut rig, _, start) = rig_of(scene(0).0, false);
        let service = trial::service_graph(&rig, t3dd_frame::service::ServiceTemplate::track());
        let (crowd, _) = add_track_in(
            &mut rig,
            "consumers.crowd",
            StepTemplate::ordinary(),
            &[StepSystem::core(&SURGE)],
            false,
            service,
            crowded_world(NEVER_AGAIN, MOVERS, (None, PEAK_MIN_BYTES)),
        );
        let (output, generation, _probe) =
            add_consumers_view(&mut rig, OutputRedraw::Continuous, start);
        let shape = Shape {
            record: false,
            ..Shape::of("scene")
        };
        let _consumer = inscribe(&mut rig, output, generation, shape, start);
        let lanes = || match t3dd_alloc::declare_account("frame.consumer_lanes") {
            Ok(account) => account.stats().reserved_bytes,
            Err(error) => panic!("the account of the consumers: {error}"),
        };
        rig.play_steps(start, 0, 12);
        let peak = lanes();
        let mut facade = RemoveOnce {
            asked: Some(crowd),
            removed: false,
        };
        let mut step = 12;
        l2_common::wait_for("the lanes of the track removed given back", || {
            let now = start.saturating_add(NanoDuration(step * STEP_120));
            l2_common::cycle_with(&mut rig.conductor, &rig.scheduler, &mut facade, now);
            step += 1;
            facade.removed && lanes() * PEAK_GIVES < peak
        });
    });
}

/// Without a window (`frame.publish.peak_release_ms` empty), the memory of a peak stays.
#[test]
fn without_a_window_a_peak_keeps_its_memory() {
    within_alone(|| {
        let systems = [StepSystem::core(&SURGE), StepSystem::core(&WRITE_ROWS)];
        let mut crowded = Crowded::new(NEVER_AGAIN, MOVERS, (None, PEAK_MIN_BYTES), &systems);
        let peak = crowded.play(2);
        // Past the default window, how often the settings are read again: twice.
        let window = FramePublishSettings::PEAK_RELEASE_MS_DEFAULT.unwrap_or_default();
        let window = NanoDuration::from_millis(u64::from(window)).0 / STEP_120;
        for _ in 0..2 {
            crowded.step += window;
            crowded.play(4);
        }
        assert_eq!(crowded.held(), peak);
        assert_eq!(crowded.served(), 0);
    });
}

/// Fixed (test): the steps of a late stage, past the most steps a track keeps pending: each
/// backlog is as deep as a backlog may be.
const DEEPEST: u64 = 24;

/// Several backlogs as deep as they may be, one after the other, their slots taken by a consumer
/// that keeps its packages two images: no step nor image makes, frees or resizes a buffer of the
/// publication, of the consumer, nor of the channel it takes, and every row reaches the consumer.
#[test]
fn deep_backlogs_in_a_row_make_no_buffer_with_a_consumer() {
    for with_channel in [false, true] {
        within_alone(move || backlogs_in_a_row(with_channel));
    }
}

/// `deep_backlogs_in_a_row_make_no_buffer_with_a_consumer`, the consumer taking the channel of the
/// rows too when `with_channel`.
fn backlogs_in_a_row(with_channel: bool) {
    let (world, truth, _) = scene(300);
    let (mut rig, _, start, rows) = rig_with_channel(&FrameSettings::default(), 2, world);
    let (output, generation, probe) = add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
    let scene = Shape::of("scene");
    let shape = if with_channel {
        scene.with_rows(rows)
    } else {
        scene
    };
    let consumer = inscribe(&mut rig, output, generation, shape, start);
    let mut step = 0;
    let mut play = |rig: &mut Rig, steps: u64| {
        trial::play(rig, start, step..step + steps);
        step += steps;
    };
    let memory = |rig: &Rig| {
        let mut held = publication_memory(&rig.scheduler);
        match t3dd_alloc::declare_account(Rows::ACCOUNT) {
            Ok(account) => held.push((account.stats().blocks, account.stats().reserved_bytes)),
            Err(error) => panic!("the account of the rows: {error}"),
        }
        held
    };
    play(&mut rig, 48);
    let before = memory(&rig);
    let taken = probe.taken.load(Ordering::Acquire);
    for calm in [1, 2, 3, 1, 2, 3] {
        probe.stalled.store(true, Ordering::Release);
        play(&mut rig, DEEPEST);
        assert_eq!(
            memory(&rig),
            before,
            "a backlog, with a channel: {with_channel}"
        );
        probe.stalled.store(false, Ordering::Release);
        play(&mut rig, calm);
        assert_eq!(
            memory(&rig),
            before,
            "its images, with a channel: {with_channel}"
        );
    }
    assert!(probe.taken.load(Ordering::Acquire) > taken, "slots taken");
    play(&mut rig, 300);
    let seen = consumer.seen();
    assert!(
        seen.slots.iter().any(|slot| !slot.held),
        "a backlog lent, its lanes past those the packages share"
    );
    assert_eq!(seen.rows, truth, "every row, whether its slot was lent");
    if with_channel {
        assert_eq!(seen.channel_rows, truth, "every value of the channel");
    }
}

#[test]
fn consumer_is_called_once_per_image_even_without_a_slot() {
    within(|| {
        let (world, _, _) = scene(0);
        // A paused track plays no step: no image takes a slot.
        let (mut rig, _, start) = rig_of(world, true);
        let (output, generation, probe) =
            add_consumers_view(&mut rig, OutputRedraw::Continuous, start);
        let consumer = inscribe(&mut rig, output, generation, Shape::of("scene"), start);
        let images = probe.images.load(Ordering::Acquire);
        let calls = consumer.seen().calls.len();
        trial::play(&mut rig, start, 1..13);
        let drawn = probe.images.load(Ordering::Acquire) - images;
        assert!(drawn >= 10, "the stage drew without a step: {drawn}");
        let seen = consumer.seen();
        let called = seen.calls.len() - calls;
        assert_eq!(u64::try_from(called).unwrap_or(u64::MAX), drawn);
        assert!(seen.slots.is_empty(), "no slot was taken");
        let mut ordered = seen.calls.clone();
        ordered.dedup();
        assert_eq!(ordered, seen.calls, "once per image");
    });
}

#[test]
fn head_records_come_first_in_what_is_taken() {
    within(|| {
        let (world, _, entities) = scene(0);
        let (mut rig, track, start) = rig_of(world, false);
        let (output, generation, _) = add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        let consumer = inscribe(&mut rig, output, generation, Shape::of("scene"), start);
        trial::play(&mut rig, start, 0..6);
        // One entity destroyed, then one made, which takes its index again: one step publishes
        // the disappearance of the index and the record of its new owner.
        let Some(&gone) = entities.first() else {
            panic!("an entity");
        };
        let lot = rig.home_lot(track);
        assert!(lot.world.destroy_now(gone).is_ok());
        let placed = Placement {
            position: WorldPosition::from_array([-5.0, 0.0, 0.0]),
            ..Placement::default()
        };
        let Ok(made) = lot.world.create_now(&mut ReflectedValues(&[
            (Placement::DECL, &placed),
            (GlobalPlacement::DECL, &GlobalPlacement::default()),
        ])) else {
            panic!("an entity made");
        };
        let index = gone.raw().index();
        assert_eq!(made.raw().index(), index, "the index taken again");
        trial::play(&mut rig, start, 6..10);
        let seen = consumer.seen();
        let step = seen
            .slots
            .iter()
            .flat_map(|slot| slot.records.iter())
            .find(|records| {
                records
                    .iter()
                    .any(|&(instance, flags)| instance == index && flags & flags::VANISHED != 0)
            })
            .unwrap_or_else(|| panic!("a step says the disappearance"));
        let vanished = step
            .iter()
            .position(|&(instance, flags)| instance == index && flags & flags::VANISHED != 0);
        let owner = step
            .iter()
            .position(|&(instance, flags)| instance == index && flags & flags::VANISHED == 0);
        assert!(
            matches!((vanished, owner), (Some(vanished), Some(owner)) if vanished < owner),
            "the disappearance comes before the new owner: {vanished:?} {owner:?}"
        );
        assert_eq!(seen.rows.get(&index), Some(&-5.0), "the new owner kept");
    });
}

#[test]
fn step_numbers_and_complete_flags_reach_the_consumer() {
    within(|| {
        let (world, truth, _) = scene(8);
        let (mut rig, _, start) = rig_of(world, false);
        let (output, generation, _) = add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        let consumer = inscribe(&mut rig, output, generation, Shape::of("scene"), start);
        trial::play(&mut rig, start, 0..24);
        let seen = consumer.seen();
        let ticks: Vec<u64> = seen
            .slots
            .iter()
            .flat_map(|slot| slot.ticks.iter().copied())
            .collect();
        let completes: Vec<bool> = seen
            .slots
            .iter()
            .flat_map(|slot| slot.completes.iter().copied())
            .collect();
        assert!(ticks.len() > 16, "the steps reached it: {ticks:?}");
        assert!(
            ticks.windows(2).all(|pair| pair[1] == pair[0] + 1),
            "each step once, in order: {ticks:?}"
        );
        assert_eq!(completes.first(), Some(&true), "the run opens complete");
        assert_eq!(completes.iter().filter(|&&complete| complete).count(), 1);
        assert_eq!(seen.rows, truth, "it holds the scene");
    });
}

#[test]
fn taken_buffers_come_back_only_through_the_image_given() {
    within(|| {
        let (world, _, _) = scene(48);
        let (mut rig, _, start) = rig_of(world, false);
        let (output, generation, _) = add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        let shape = Shape {
            lag: Some(3),
            images: 4,
            ..Shape::of("scene")
        };
        let consumer = inscribe(&mut rig, output, generation, shape, start);
        trial::play(&mut rig, start, 0..40);
        let seen = consumer.seen();
        assert!(
            seen.given_back.iter().any(|&(given, _)| given > 0),
            "packages came back"
        );
        for &(given, expected) in &seen.given_back {
            assert_eq!(
                given, expected,
                "only the packages of the images given back"
            );
        }
    });
}

#[test]
fn short_reserve_lends_without_waiting_and_counts() {
    within(|| {
        let (world, _, _) = scene(48);
        let (mut rig, _, start) = rig_of(world, false);
        let (output, generation, probe) =
            add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        // A consumer that never gives a package back: its reserve is short from the start.
        let shape = Shape::never_given_back("scene");
        let consumer = inscribe(&mut rig, output, generation, shape, start);
        let images = probe.images.load(Ordering::Acquire);
        trial::play(&mut rig, start, 0..40);
        assert!(
            probe.images.load(Ordering::Acquire) - images >= 30,
            "no image waited"
        );
        let seen = consumer.seen();
        assert!(
            seen.slots
                .iter()
                .any(|slot| !slot.held && !slot.lanes.is_empty()),
            "slots lent for the call, read in place"
        );
        drop(seen);
        let registry = registry_of(&rig);
        let list: ConsumerList = result_at_once(&registry, FrameConsumerListCommand::NAME, "{}");
        let lent = list
            .outputs
            .first()
            .and_then(|stage| stage.consumers.first())
            .map_or(0, |entry| entry.lent);
        assert!(lent > 0, "the images it was lent at are counted");
    });
}

#[test]
fn a_second_stage_of_the_same_key_finds_the_steps_already_taken() {
    within(|| {
        let (world, _, _) = scene(16);
        let (mut rig, _, start) = rig_of(world, false);
        let ((first, first_generation), (second, second_generation)) = two_stages(&mut rig, start);
        let taker = inscribe(&mut rig, first, first_generation, Shape::of("scene"), start);
        let follower = inscribe(
            &mut rig,
            second,
            second_generation,
            Shape::of("scene"),
            start,
        );
        trial::play(&mut rig, start, 0..24);
        let taken: Vec<u64> = taker
            .seen()
            .slots
            .iter()
            .flat_map(|slot| slot.ticks.clone())
            .collect();
        let follower = follower.seen();
        assert!(
            !follower.slots.is_empty(),
            "the second stage read the slots"
        );
        assert!(
            follower
                .slots
                .iter()
                .all(|slot| slot.already && slot.lanes.is_empty()),
            "taken already by its key, the numbers of its steps only"
        );
        let numbers: Vec<u64> = follower
            .slots
            .iter()
            .flat_map(|slot| slot.ticks.clone())
            .collect();
        assert!(numbers.iter().all(|tick| taken.contains(tick)));
    });
}

#[test]
fn a_second_key_taking_the_same_lanes_is_refused() {
    within(|| {
        let (world, _, _) = scene(0);
        let (mut rig, _, start) = rig_of(world, false);
        let (output, generation, _) = add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        let _scene = inscribe(&mut rig, output, generation, Shape::of("scene"), start);
        let mut other = deposit(&rig, output, generation, Shape::of("another_scene"));
        rig.settle(start);
        assert_eq!(
            other.lease.state(),
            ConsumerState::Refused(t3dd_frame::publish::codes::CONSUMER_CONFLICT)
        );
        assert!(
            other.dropped.load(Ordering::Acquire),
            "the consumer refused fell"
        );
        // A consumer of the same key is taken.
        let _same = inscribe(&mut rig, output, generation, Shape::of("scene"), start);
    });
}

#[test]
fn a_consumer_added_late_gets_a_complete_publication() {
    within(|| {
        let (world, truth, _) = scene(8);
        let (mut rig, _, start) = rig_of(world, false);
        let (output, generation, _) = add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        trial::play(&mut rig, start, 0..30);
        // Nothing moves any more: without a complete publication, a consumer added now would
        // receive nothing of the scene.
        let now = start.saturating_add(NanoDuration(30 * STEP_120));
        let late = inscribe(&mut rig, output, generation, Shape::of("scene"), now);
        trial::play(&mut rig, start, 30..40);
        let seen = late.seen();
        assert_eq!(seen.rows, truth, "it holds every row");
        assert_eq!(seen.completes, 1, "one complete publication");
    });
}

/// Slots published before a consumer was inscribed still wait for its stage: each says only what
/// moved in a scene it never received. The first step it is given is the complete publication
/// (request 309), whatever the slot that holds it joined before it. Fault: the steps before given (an
/// image shown without the scene).
#[test]
fn a_consumer_is_given_nothing_before_its_complete_publication() {
    within(|| {
        let (world, truth, _) = scene(8);
        let (mut rig, _, start) = rig_of(world, false);
        let (output, generation, probe) =
            add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        trial::play(&mut rig, start, 0..FIRST_HOP);
        // Two steps, each with its jump, published for a stage that asks for no image.
        probe.stalled.store(true, Ordering::Release);
        let images = probe.images.load(Ordering::Acquire);
        let stalled = FIRST_HOP + 2;
        trial::play(&mut rig, start, FIRST_HOP..stalled);
        let now = start.saturating_add(NanoDuration(stalled * STEP_120));
        let consumer = inscribe(&mut rig, output, generation, Shape::of("scene"), now);
        assert_eq!(
            probe.images.load(Ordering::Acquire),
            images,
            "the slots still wait"
        );
        probe.stalled.store(false, Ordering::Release);
        trial::play(&mut rig, start, stalled..stalled + 30);
        let seen = consumer.seen();
        assert_eq!(
            seen.slots
                .first()
                .and_then(|slot| slot.completes.first().copied()),
            Some(true),
            "the complete publication first: {:?}",
            seen.slots
        );
        assert_eq!(seen.completes, 1, "one complete publication");
        assert_eq!(seen.rows, truth, "it holds every row");
    });
}

#[test]
fn late_channel_is_handed_to_every_consumer() {
    within(|| {
        let (world, _, _) = scene(0);
        let (mut rig, _, start) = rig_of(world, true);
        let (output, generation, probe) =
            add_consumers_view(&mut rig, OutputRedraw::Continuous, start);
        let render = inscribe(&mut rig, output, generation, Shape::of("scene"), start);
        let sound = inscribe(
            &mut rig,
            output,
            generation,
            Shape {
                placements: false,
                ..Shape::of("sound")
            },
            start,
        );
        *probe.late.locked() = vec![3, 5, 7];
        trial::play(&mut rig, start, 1..5);
        probe.late.locked().push(9);
        trial::play(&mut rig, start, 5..9);
        for consumer in [&render, &sound] {
            let seen = consumer.seen();
            let three = seen.late.iter().filter(|(len, _)| *len == 3).count();
            let four = seen.late.iter().filter(|(len, _)| *len == 4).count();
            assert!(three > 1 && four > 1, "both lengths seen: {:?}", seen.late);
            // Here the records change only by their count: the version moves exactly then.
            assert!(
                seen.late
                    .windows(2)
                    .all(|pair| (pair[0].0 != pair[1].0) == (pair[0].1 != pair[1].1)),
                "the version moves only when a record changes: {:?}",
                seen.late
            );
        }
        // The render was inscribed one image before the sound: at each image both are fed, the
        // same channel to both.
        let render = render.seen().late.clone();
        let sound = sound.seen().late.clone();
        let both = render.len().min(sound.len());
        assert!(both > 4);
        assert_eq!(
            render.get(render.len() - both..),
            sound.get(sound.len() - both..),
            "the same channel to both"
        );
    });
}

#[test]
fn dropped_consumer_lease_removes_it_between_cycles() {
    within(|| {
        let (world, _, _) = scene(0);
        let (mut rig, _, start) = rig_of(world, true);
        let (output, generation, _) = add_consumers_view(&mut rig, OutputRedraw::Continuous, start);
        let consumer = inscribe(&mut rig, output, generation, Shape::of("scene"), start);
        trial::play(&mut rig, start, 1..4);
        let Inscribed {
            lease,
            calls,
            dropped,
            ..
        } = consumer;
        assert!(calls.load(Ordering::Acquire) > 0);
        drop(lease);
        trial::play(&mut rig, start, 4..6);
        assert!(dropped.load(Ordering::Acquire), "the consumer fell");
        let after = calls.load(Ordering::Acquire);
        trial::play(&mut rig, start, 6..10);
        assert_eq!(calls.load(Ordering::Acquire), after, "never fed again");
        let registry = registry_of(&rig);
        let list: ConsumerList = result_at_once(&registry, FrameConsumerListCommand::NAME, "{}");
        assert!(list.outputs.is_empty(), "no consumer listed");
    });
}

#[test]
fn reserve_room_is_said_by_the_list() {
    within(|| {
        let (world, _, _) = scene(32);
        let (mut rig, _, start) = rig_of(world, false);
        let (output, generation, _) = add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        let _consumer = inscribe(&mut rig, output, generation, Shape::of("scene"), start);
        trial::play(&mut rig, start, 0..20);
        let registry = registry_of(&rig);
        let list: ConsumerList = result_at_once(&registry, FrameConsumerListCommand::NAME, "{}");
        let Some(entry) = list
            .outputs
            .first()
            .and_then(|stage| stage.consumers.first())
        else {
            panic!("one consumer listed");
        };
        assert_eq!(entry.key, "scene");
        assert_eq!(entry.module, MODULE.0);
        assert!(entry.placements);
        assert!(entry.images > 0 && entry.steps > 0);
        assert!(entry.packages > 0, "it holds packages");
        assert!(
            entry.bytes >= entry.packages * 64,
            "the bytes its reserve holds are said: {}",
            entry.bytes
        );
        assert_eq!(list.requests_in_flight, 0, "its answer was read");
    });
}

/// The repair (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` and
/// `011-plan-de-tests-et-mesures.md`, `003-graphe-d-un-pas.md` A55.6 (c), `011-plan-de-tests-et-mesures.md` A57.12 (d)): a
/// consumer of a stage that may skip, whose slots the lots took back while it drew nothing, holds
/// every jump at its next image, in its placements and in the channel of a module, the lots that
/// took them back having published them again.
#[test]
fn a_skipped_slot_is_repaired_for_the_consumer() {
    within(|| {
        let hops = 24;
        let (world, truth, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: 2,
            ..FrameSettings::default()
        };
        let (mut rig, _, start, rows) = rig_with_channel(&settings, 2, world);
        let (_, _, _master) = add_stage(
            &mut rig,
            "consumers_master",
            true,
            OutputRedraw::WhileAwake,
            start,
        );
        let (wall, generation, probe) = add_stage(
            &mut rig,
            "consumers_wall",
            false,
            OutputRedraw::WhileAwake,
            start,
        );
        let consumer = inscribe(
            &mut rig,
            wall,
            generation,
            Shape::of("wall").with_rows(rows),
            start,
        );
        trial::play(&mut rig, start, 0..FIRST_HOP);
        probe.stalled.store(true, Ordering::Release);
        let end = FIRST_HOP + u64::from(hops) + 4;
        trial::play(&mut rig, start, FIRST_HOP..end);
        let taken_back = rig.conductor.steps_skipped(wall).unwrap_or(0);
        assert!(taken_back > 0, "slots of the wall were taken back");
        probe.stalled.store(false, Ordering::Release);
        let images = probe.images.load(Ordering::Acquire);
        trial::play(&mut rig, start, end..end + 1);
        assert_eq!(probe.images.load(Ordering::Acquire), images + 1);
        let seen = consumer.seen();
        assert_eq!(
            seen.rows, truth,
            "the consumer holds what the slots taken back held"
        );
        assert_eq!(
            seen.channel_rows, truth,
            "the channel of the module is repaired as the placements are"
        );
    });
}

/// The values of a channel come in the order of the blocks, so of the rows, whatever the
/// workers: a world of several blocks and two archetypes, whose writer says the index of each
/// row changed; the lanes of the blocks of its complete publication, end to end, are the same at
/// 1, 2 and every worker, and they are the order of the records of the placements.
#[test]
fn channel_values_come_in_block_order_whatever_the_workers() {
    within(|| {
        let every = std::thread::available_parallelism()
            .ok()
            .and_then(|count| u32::try_from(count.get()).ok())
            .unwrap_or(1)
            .max(3);
        let mut orders = Vec::new();
        for workers in [1, 2, every] {
            let rules = t3dd_ecs::test_support::test_rules_with_l1d(4 * 1024);
            let (world, _, _) = scene_under(&rules, 400, 200);
            let (mut rig, _, start, rows) =
                rig_with_channel(&FrameSettings::default(), workers, world);
            let (output, generation, _) =
                add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
            let consumer = inscribe(
                &mut rig,
                output,
                generation,
                Shape::of("scene").with_rows(rows),
                start,
            );
            trial::play(&mut rig, start, 0..3);
            let seen = consumer.seen();
            let (slot, step) = seen
                .slots
                .iter()
                .flat_map(|slot| (0..slot.heads.len()).map(move |step| (slot, step)))
                .find(|(slot, step)| {
                    slot.heads.get(*step).is_some_and(|head| {
                        head.first().is_some_and(|said| said.kind == HEAD_COMPLETE)
                    })
                })
                .unwrap_or_else(|| panic!("a complete publication of the channel"));
            let order: Vec<u32> = slot.blocks[step]
                .iter()
                .filter(|said| said.kind == ROW)
                .map(|said| said.index)
                .collect();
            let records: Vec<u32> = slot.records[step]
                .iter()
                .map(|&(instance, _)| instance)
                .collect();
            assert_eq!(order.len(), 600, "every row, at {workers} workers");
            assert_eq!(
                order, records,
                "the order of the rows, at {workers} workers"
            );
            assert!(
                slot.channel_lanes.len() > 3,
                "several blocks: {} lanes",
                slot.channel_lanes.len()
            );
            orders.push(order);
        }
        assert!(
            orders.windows(2).all(|pair| pair[0] == pair[1]),
            "the same order whatever the workers"
        );
    });
}

/// A module's channel follows the resume
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/011-plan-de-tests-et-mesures.md` A57.12 (b)):
/// a late stage that may skip steps loses no value of it, which no writer gives
/// twice; then a consumer inscribed in play asks a resume « never », and the writer gives every
/// row, its head saying « complete ».
#[test]
fn a_module_channel_follows_the_resume() {
    within(|| {
        let hops = 12;
        let (world, truth, _) = scene(hops);
        let settings = FrameSettings {
            pipeline_slots: 2,
            ..FrameSettings::default()
        };
        let (mut rig, _, start, rows) = rig_with_channel(&settings, 2, world);
        let (_, _, _master) = add_stage(
            &mut rig,
            "consumers_master",
            true,
            OutputRedraw::WhileAwake,
            start,
        );
        let (wall, generation, probe) = add_stage(
            &mut rig,
            "consumers_wall",
            false,
            OutputRedraw::WhileAwake,
            start,
        );
        let wall_consumer = inscribe(
            &mut rig,
            wall,
            generation,
            Shape::of("wall").with_rows(rows),
            start,
        );
        trial::play(&mut rig, start, 0..FIRST_HOP);
        probe.stalled.store(true, Ordering::Release);
        // Every jump played while the wall draws nothing, then still steps: nothing the writer
        // watches moves any more.
        let end = FIRST_HOP + u64::from(hops) + 8;
        trial::play(&mut rig, start, FIRST_HOP..end);
        assert!(rig.conductor.steps_skipped(wall).unwrap_or(0) > 0);
        let redone = channel_entry(&rig).rounds_redone;
        probe.stalled.store(false, Ordering::Release);
        trial::play(&mut rig, start, end..end + 2);
        assert_eq!(
            wall_consumer.seen().channel_rows,
            truth,
            "every value kept for it"
        );
        assert_eq!(
            channel_entry(&rig).rounds_redone,
            redone,
            "no value written twice"
        );
        // The wall's consumer leaves, a consumer of another key is inscribed in play: a resume
        // « never », a complete publication of the channel though nothing moves.
        drop(wall_consumer.lease);
        trial::play(&mut rig, start, end + 2..end + 3);
        let now = start.saturating_add(NanoDuration((end + 3) * STEP_120));
        let (view, view_generation, _) =
            add_consumers_view(&mut rig, OutputRedraw::WhileAwake, now);
        let late = inscribe(
            &mut rig,
            view,
            view_generation,
            Shape::of("late").with_rows(rows),
            now,
        );
        trial::play(&mut rig, start, end + 3..end + 7);
        let seen = late.seen();
        assert_eq!(seen.channel_completes, 1, "one complete publication");
        assert_eq!(seen.channel_rows, truth, "every row");
    });
}

/// The entry of the channel of the rows in `frame.channel.list`.
fn channel_entry(rig: &Rig) -> t3dd_frame::commands::ChannelListEntry {
    let list: ChannelList = result_at_once(&registry_of(rig), FrameChannelListCommand::NAME, "{}");
    list.channels
        .into_iter()
        .find(|entry| entry.name == Rows::NAME.as_str())
        .unwrap_or_else(|| panic!("the channel of the rows is listed"))
}

/// The values of a channel reach its consumer without a copy
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/011-plan-de-tests-et-mesures.md` A57.12 (e)):
/// every lane the consumer receives is a buffer the slot held as node 10 handed it
/// over.
#[test]
fn channel_values_reach_the_consumer_without_a_copy() {
    within(|| {
        let (world, truth, _) = scene(16);
        let (mut rig, _, start, rows) = rig_with_channel(&FrameSettings::default(), 2, world);
        let (output, generation, probe) =
            add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        *probe.channel.locked() = Some(rows);
        let consumer = inscribe(
            &mut rig,
            output,
            generation,
            Shape::of("scene").with_rows(rows),
            start,
        );
        trial::play(&mut rig, start, 0..24);
        let written = probe.channel_written.locked().clone();
        let seen = consumer.seen();
        let received: Vec<usize> = seen
            .slots
            .iter()
            .flat_map(|slot| slot.channel_lanes.iter().copied())
            .collect();
        assert!(
            !received.is_empty(),
            "the consumer received lanes of the channel"
        );
        assert!(
            received.iter().all(|lane| written.contains(lane)),
            "every lane received is a buffer the slot held, never a copy"
        );
        assert_eq!(seen.channel_rows, truth, "and they say the scene");
        // The list says the values of the last step that wrote the channel.
        drop(seen);
        assert!(channel_entry(&rig).values_last_step > 0);
    });
}

/// The image that feeds a consumer of a channel allocates nothing once warm
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/011-plan-de-tests-et-mesures.md` A57.12 (c)):
/// the lanes of the channel it takes go round with those of the placements.
#[test]
fn a_consumer_of_a_channel_allocates_nothing_once_warm() {
    within(|| {
        let (world, _, _) = scene(64);
        let (mut rig, _, start, rows) = rig_with_channel(&FrameSettings::default(), 2, world);
        let (output, generation, probe) =
            add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        let shape = Shape {
            record: false,
            ..Shape::of("scene").with_rows(rows)
        };
        let consumer = inscribe(&mut rig, output, generation, shape, start);
        trial::play(&mut rig, start, 0..24);
        probe.measure.store(true, Ordering::Release);
        let calls = consumer.calls.load(Ordering::Acquire);
        trial::play(&mut rig, start, 24..48);
        assert!(
            consumer.calls.load(Ordering::Acquire) > calls,
            "fed while measured"
        );
        // The trim of the point of service, then a complete publication (a consumer inscribed in
        // play asks a resume « never »): the images that follow allocate nothing either.
        let now = start.saturating_add(NanoDuration(48 * STEP_120));
        let mut trim = l2_common::TrimOnce {
            track: Some(TrackId::MAIN),
        };
        let back = t3dd_base::test_support::until_within(
            t3dd_base::test_support::TEST_WAIT_LIMIT,
            core::time::Duration::ZERO,
            &mut || {
                l2_common::cycle_with(&mut rig.conductor, &rig.scheduler, &mut trim, now);
                trim.track.is_none() && rig.conductor.in_flight() == 0
            },
        );
        assert!(back, "the lot of the trim came back");
        let redone = channel_entry(&rig).rounds_redone;
        let watcher = Shape {
            placements: false,
            record: false,
            ..Shape::of("watcher")
        };
        let _watcher = inscribe(&mut rig, output, generation, watcher, now);
        let calls = consumer.calls.load(Ordering::Acquire);
        trial::play(&mut rig, start, 49..80);
        assert!(
            channel_entry(&rig).rounds_redone > redone,
            "the channel published complete"
        );
        assert!(
            consumer.calls.load(Ordering::Acquire) > calls,
            "fed after the trim"
        );
        assert_eq!(probe.allocations.load(Ordering::Acquire), 0);
    });
}

/// Two stages drawn at every step, `consumers_first` then `consumers_second`: their outputs and
/// generations.
fn two_stages(rig: &mut Rig, start: Nanos) -> ((OutputId, u32), (OutputId, u32)) {
    let (first, first_generation, _) = add_stage(
        rig,
        "consumers_first",
        true,
        OutputRedraw::WhileAwake,
        start,
    );
    let (second, second_generation, _) = add_stage(
        rig,
        "consumers_second",
        true,
        OutputRedraw::WhileAwake,
        start,
    );
    ((first, first_generation), (second, second_generation))
}

/// The registry of the commands `frame.*` with the board of `rig` published.
fn registry_of(rig: &Rig) -> t3dd_command::Registry {
    let door = OutputBoardDoor::of(&rig.conductor.output_board());
    test_registry(&[&FRAME_SET], vec![Box::new(door)]).unwrap_or_else(|said| panic!("{said}"))
}

/// A consumer whose reserve was made for other channels than it says it wants is refused: the
/// place of a channel in its packages would not be its place in what it wants.
#[test]
fn a_reserve_made_for_other_channels_is_refused() {
    within(|| {
        let (world, _, _) = scene(0);
        let (mut rig, _, start) = rig_of(world, false);
        let (output, generation, _) = add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        let Ok(account) = t3dd_alloc::declare_account("test.frame.consumers_odd") else {
            panic!("an account");
        };
        let Ok(channel) = rig.conductor.output_board().channels().declare::<u32>(
            name_key("odd"),
            ModuleName("frame_test"),
            account,
        ) else {
            panic!("a channel");
        };
        let mut odd = deposit(
            &rig,
            output,
            generation,
            Shape {
                odd_channel: Some(channel),
                ..Shape::of("scene")
            },
        );
        rig.settle(start);
        assert_eq!(
            odd.lease.state(),
            ConsumerState::Refused(t3dd_frame::publish::codes::CHANNEL_TYPE_MISMATCH)
        );
    });
}

/// The channels a consumer wants are a set: a reserve made for the same channels in another
/// order is taken, and so is a consumer of the same key that names them in another order.
#[test]
fn channels_are_compared_as_sets() {
    within(|| {
        let (world, _, _) = scene(0);
        let (mut rig, _, start) = rig_of(world, false);
        let ((first, first_generation), (second, second_generation)) = two_stages(&mut rig, start);
        let (lights, bones) =
            lights_and_bones(&rig, "test.frame.consumers_sets", ModuleName("frame_test"));
        let reversed = Shape {
            two_channels: Some((lights, bones)),
            ..Shape::of("scene")
        };
        let _taker = inscribe(&mut rig, first, first_generation, reversed, start);
        let straight = Shape {
            two_channels: Some((bones, lights)),
            ..Shape::of("scene")
        };
        let _follower = inscribe(&mut rig, second, second_generation, straight, start);
        // Each channel names the module that declared it.
        let list: ChannelList =
            result_at_once(&registry_of(&rig), FrameChannelListCommand::NAME, "{}");
        assert_eq!(list.channels.len(), 2);
        assert!(
            list.channels
                .iter()
                .all(|channel| channel.module == "frame_test")
        );
    });
}

/// A consumer of a key already held with other wants is refused: a key takes the same on every
/// stage, so that what it took on one is all it wants on the next.
#[test]
fn a_key_with_other_wants_is_refused() {
    within(|| {
        let (world, _, _) = scene(0);
        let (mut rig, _, start) = rig_of(world, false);
        let ((first, first_generation), (second, second_generation)) = two_stages(&mut rig, start);
        let _scene = inscribe(&mut rig, first, first_generation, Shape::of("scene"), start);
        let mut other = deposit(
            &rig,
            second,
            second_generation,
            Shape {
                placements: false,
                ..Shape::of("scene")
            },
        );
        rig.settle(start);
        assert_eq!(
            other.lease.state(),
            ConsumerState::Refused(t3dd_frame::publish::codes::CONSUMER_CONFLICT)
        );
    });
}

/// A reserve that never gets its packages back grows only up to its bound
/// (`frame.consumers.reserve_growth_max_images` images past what its consumer said): past it,
/// its slots are lent and counted, and the vectors it holds stay bounded.
#[test]
fn a_short_reserve_grows_no_further_than_its_bound() {
    within(|| {
        let (world, _, _) = scene(48);
        let (mut rig, _, start) = rig_of(world, false);
        let (output, generation, _) = add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        let shape = Shape::never_given_back("scene");
        let _consumer = inscribe(&mut rig, output, generation, shape, start);
        trial::play(&mut rig, start, 0..60);
        let list: ConsumerList =
            result_at_once(&registry_of(&rig), FrameConsumerListCommand::NAME, "{}");
        let Some(entry) = list
            .outputs
            .first()
            .and_then(|stage| stage.consumers.first())
        else {
            panic!("one consumer listed");
        };
        let most = u64::from(
            1 + t3dd_frame::settings::FrameConsumerSettings::default().reserve_growth_max_images,
        );
        assert_eq!(
            entry.packages, most,
            "it holds its bound of packages, no more"
        );
        assert!(entry.lent > 0, "past it, slots are lent");
    });
}

/// A slot lent to a consumer whose reserve is short is taken all the same: a consumer of the same
/// key on a stage after never takes it again.
#[test]
fn a_slot_lent_is_taken_for_its_key() {
    within(|| {
        let (world, _, _) = scene(48);
        let (mut rig, _, start) = rig_of(world, false);
        let ((first, first_generation), (second, second_generation)) = two_stages(&mut rig, start);
        let taker = inscribe(
            &mut rig,
            first,
            first_generation,
            Shape::never_given_back("scene"),
            start,
        );
        let follower = inscribe(
            &mut rig,
            second,
            second_generation,
            Shape::of("scene"),
            start,
        );
        trial::play(&mut rig, start, 0..40);
        assert!(
            taker.seen().slots.iter().any(|slot| !slot.held),
            "the first stage lent slots"
        );
        let follower = follower.seen();
        assert!(
            !follower.slots.is_empty(),
            "the second stage read the slots"
        );
        assert!(
            follower.slots.iter().all(|slot| slot.already),
            "every slot, lent or held, is taken by its key"
        );
    });
}

/// `frame.consumer.list` on a stage that does not exist says so.
#[test]
fn the_list_of_a_stage_gone_says_it_unknown() {
    within(|| {
        let (world, _, _) = scene(0);
        let (mut rig, _, start) = rig_of(world, false);
        let (output, _, _) = add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        let registry = registry_of(&rig);
        let held = format!("{{\"output\":{}}}", output.to_raw());
        assert!(
            result_now::<ConsumerList>(&registry, FrameConsumerListCommand::NAME, &held).is_ok()
        );
        let none = format!("{{\"output\":{}}}", output.to_raw() + 1);
        let refused = result_now::<ConsumerList>(&registry, FrameConsumerListCommand::NAME, &none);
        assert!(
            refused.is_err_and(|said| said.contains("frame.unknown_output")),
            "a stage that does not exist"
        );
    });
}

/// `frame.consumer.list` says the state of each lease that waits: a request not applied yet,
/// then added and not read, or refused and not read with its code; read, it is said no more.
#[test]
fn the_list_says_each_lease_that_waits() {
    within(|| {
        let (world, _, _) = scene(0);
        let (mut rig, _, start) = rig_of(world, false);
        let (output, generation, _) = add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        let registry = registry_of(&rig);
        let waiting = |registry: &t3dd_command::Registry| {
            let list: ConsumerList = result_at_once(registry, FrameConsumerListCommand::NAME, "{}");
            list.waiting
        };
        let mut scene = deposit(&rig, output, generation, Shape::of("scene"));
        let said = waiting(&registry);
        assert_eq!(said.len(), 1, "{said:?}");
        let first = said.first().cloned().unwrap_or_default();
        assert_eq!(
            (first.state.as_str(), first.output, first.generation),
            ("waiting", u32::from(output.to_raw()), generation)
        );
        let mut other = deposit(&rig, output, generation, Shape::of("another_scene"));
        rig.settle(start);
        let said = waiting(&registry);
        let states: Vec<(&str, Option<&str>)> = said
            .iter()
            .map(|lease| (lease.state.as_str(), lease.code.as_deref()))
            .collect();
        assert_eq!(
            states,
            [
                ("added_unread", None),
                ("refused_unread", Some("frame.consumer_conflict"))
            ]
        );
        assert!(said.first().is_some_and(|lease| lease.consumer.is_some()));
        assert_eq!(scene.lease.state(), ConsumerState::Added);
        assert!(matches!(other.lease.state(), ConsumerState::Refused(_)));
        assert!(
            waiting(&registry).is_empty(),
            "the answers read, nothing waits"
        );
    });
}

/// A reserve made for more slots an image takes than there may be tracks
/// (`frame.tracks.limit`) is refused at the inscription: an image takes one slot of each track
/// at most.
#[test]
fn a_reserve_past_the_tracks_limit_is_refused() {
    within(|| {
        let (world, _, _) = scene(0);
        let (mut rig, _, start) = rig_of(world, false);
        let (output, generation, _) = add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        let limit = t3dd_base::saturated_u32(FrameSettings::default().tracks_limit);
        let mut past = deposit(
            &rig,
            output,
            generation,
            Shape {
                slots: limit.saturating_add(1),
                images: 1,
                ..Shape::of("scene")
            },
        );
        rig.settle(start);
        assert_eq!(
            past.lease.state(),
            ConsumerState::Refused(t3dd_frame::publish::codes::CONSUMERS_FULL)
        );
        let _within = inscribe(
            &mut rig,
            output,
            generation,
            Shape {
                slots: limit,
                images: 1,
                ..Shape::of("scene")
            },
            start,
        );
    });
}

/// Fixed (test): the values the tests write for every stage in the file of the project, each
/// other than its default: the places of activity of a stage, its consumers, the channels a
/// consumer takes, the margin and the growth of a reserve, the records presented late its
/// channel holds.
const HOLDERS: u64 = 1;
/// See `HOLDERS`.
const CONSUMERS: u64 = 1;
/// See `HOLDERS`.
const CHANNELS: u64 = 1;
/// See `HOLDERS`.
const MARGIN: u64 = 2;
/// See `HOLDERS`.
const GROWTH: u64 = 2;
/// See `HOLDERS`.
const LATE_RESERVE: u64 = 2;

/// Gives the main track of `rig` a settings service in which `name` holds `value` in the file of
/// the project, for every stage: the copies a stage added after it is born with
/// (`frame.consumers.*`, `frame.output.activity_holders_max`, of the scope of an output).
fn written_for_the_stages(rig: &mut Rig, name: &str, value: u64) {
    let sets = [
        ("frame", FrameConsumerSettings::DECL),
        ("frame", OutputBoardSettings::DECL),
    ];
    let mut registry = l2_common::facts::registry_of(&sets);
    let mut batch = SettingsBatch::new();
    batch.push(
        1,
        t3dd_settings::test_support::project_swap(
            registry.decl_index(),
            &[(name, SettingValue::Unsigned(value))],
            1,
        ),
    );
    // No stage born yet: no version, the value changed all the same.
    let mut out = VersionOut::new();
    let _ = registry.apply_batch(&mut batch, &mut out);
    assert!(
        out.replies.iter().all(|reply| matches!(
            &reply.outcome,
            ReplyOutcome::Swapped(swap) if swap.changed == 1 && swap.errors.is_empty()
        )),
        "{name} written: {:?}",
        out.replies
    );
    let calls = commands::test_commands(Some(rig.scheduler.clock()));
    let service = Box::new(commands::test_settings_service(registry));
    rig.conductor
        .set_settings_service(trial::main_settings(&calls, service));
}

/// A rig whose stages are born with `name` at `value`, and its one stage: the rig, the stage, the
/// generation of its place, its probe, and the instant the play starts at.
fn stage_written(
    name: &str,
    value: u64,
    paused: bool,
    rule: OutputRedraw,
) -> (Rig, OutputId, u32, Arc<StageProbe>, Nanos) {
    let (world, _, _) = scene(STILL);
    let (mut rig, _, start) = rig_of(world, paused);
    written_for_the_stages(&mut rig, name, value);
    let (output, generation, probe) = add_consumers_view(&mut rig, rule, start);
    (rig, output, generation, probe, start)
}

/// The one consumer of the one stage, as `frame.consumer.list` says it.
fn listed(rig: &Rig) -> t3dd_frame::commands::ConsumerListEntry {
    let list: ConsumerList =
        result_at_once(&registry_of(rig), FrameConsumerListCommand::NAME, "{}");
    match list
        .outputs
        .first()
        .and_then(|stage| stage.consumers.first())
    {
        Some(entry) => entry.clone(),
        None => panic!("one consumer listed"),
    }
}

/// `frame.output.activity_holders_max`, written for the stages, is taken by the stage born after
/// it: its places of activity are that many, the next one refused.
#[test]
fn a_stage_takes_its_places_of_activity_from_its_copies() {
    within(|| {
        let name = OutputBoardSettings::ACTIVITY_HOLDERS_MAX_NAME;
        let (rig, output, generation, _, _) =
            stage_written(name, HOLDERS, false, OutputRedraw::WhileAwake);
        let Ok(activity) = rig
            .conductor
            .output_board()
            .output_activity(output, generation, MODULE)
        else {
            panic!("the activity of the stage");
        };
        let held: Vec<_> = (0..HOLDERS)
            .map(|_| activity.register("consumers_test.held"))
            .collect();
        assert!(held.iter().all(Result::is_ok), "its places taken");
        match activity.register("consumers_test.refused") {
            Ok(_) => panic!("a place past {name}"),
            Err(error) => assert_eq!(
                error.code,
                t3dd_frame::conductor::codes::ACTIVITY_HOLDERS_FULL
            ),
        }
    });
}

/// `frame.consumers.max_per_stage`, written for the stages, is taken by the stage born after it:
/// past that many consumers, the next one is refused.
#[test]
fn a_stage_takes_its_most_consumers_from_its_copies() {
    within(|| {
        let name = FrameConsumerSettings::MAX_PER_STAGE_NAME;
        let (mut rig, output, generation, _, start) =
            stage_written(name, CONSUMERS, false, OutputRedraw::WhileAwake);
        let _scene = inscribe(&mut rig, output, generation, Shape::of("scene"), start);
        let mut sound = deposit(
            &rig,
            output,
            generation,
            Shape {
                placements: false,
                ..Shape::of("sound")
            },
        );
        rig.settle(start);
        assert_eq!(
            sound.lease.state(),
            ConsumerState::Refused(t3dd_frame::publish::codes::CONSUMERS_FULL)
        );
    });
}

/// `frame.consumers.max_channels`, written for the stages, is taken by the stage: a consumer that
/// wants more channels is refused.
#[test]
fn a_stage_takes_the_channels_of_a_consumer_from_its_copies() {
    within(|| {
        let name = FrameConsumerSettings::MAX_CHANNELS_NAME;
        let (mut rig, output, generation, _, start) =
            stage_written(name, CHANNELS, false, OutputRedraw::WhileAwake);
        let (lights, bones) = lights_and_bones(&rig, "test.frame.consumers_channels", MODULE);
        let mut both = deposit(
            &rig,
            output,
            generation,
            Shape {
                two_channels: Some((lights, bones)),
                ..Shape::of("scene")
            },
        );
        rig.settle(start);
        assert_eq!(
            both.lease.state(),
            ConsumerState::Refused(t3dd_frame::publish::codes::CHANNELS_FULL)
        );
    });
}

/// `frame.consumers.reserve_margin_images`, written for the stages, is taken by the stage: the
/// reserve of a consumer that gives its packages back holds the images it said and that margin,
/// against the same consumer under the margin by default.
#[test]
fn a_stage_takes_the_margin_of_a_reserve_from_its_copies() {
    within(|| {
        let name = FrameConsumerSettings::RESERVE_MARGIN_IMAGES_NAME;
        let (mut rig, output, generation, _, start) =
            stage_written(name, MARGIN, false, OutputRedraw::WhileAwake);
        let shape = Shape::of("scene");
        let _consumer = inscribe(&mut rig, output, generation, shape, start);
        trial::play(&mut rig, start, 0..20);
        let written = listed(&rig).bytes;
        // The same consumer under the margin by default.
        let (world, _, _) = scene(STILL);
        let (mut rig, _, start) = rig_of(world, false);
        let (output, generation, _) = add_consumers_view(&mut rig, OutputRedraw::WhileAwake, start);
        let _consumer = inscribe(&mut rig, output, generation, shape, start);
        trial::play(&mut rig, start, 0..20);
        let by_default = listed(&rig).bytes;
        // Never short, its reserve keeps the images it said and the margin, each of the same
        // bytes: the bytes go as the images reserved.
        let images = u64::from(shape.images);
        let margin = u64::from(FrameConsumerSettings::default().reserve_margin_images);
        assert_ne!(margin, MARGIN, "the default differs");
        assert_eq!(
            written * (images + margin),
            by_default * (images + MARGIN),
            "{written} bytes reserved, {by_default} by default"
        );
    });
}

/// `frame.consumers.reserve_growth_max_images`, written for the stages, is taken by the stage: a
/// reserve that never gets its packages back grows that many images past what it said, no more.
#[test]
fn a_stage_takes_the_growth_of_a_reserve_from_its_copies() {
    within(|| {
        let name = FrameConsumerSettings::RESERVE_GROWTH_MAX_IMAGES_NAME;
        let (mut rig, output, generation, _, start) =
            stage_written(name, GROWTH, false, OutputRedraw::WhileAwake);
        let shape = Shape::never_given_back("scene");
        let _consumer = inscribe(&mut rig, output, generation, shape, start);
        trial::play(&mut rig, start, 0..60);
        let entry = listed(&rig);
        assert_eq!(entry.packages, u64::from(shape.images) + GROWTH);
        assert!(entry.lent > 0, "past it, slots are lent");
    });
}

/// `frame.consumers.late_reserve`, written for the stages, is taken by the stage born after it:
/// its channel presented late holds that many records at first, the others lost for that image.
#[test]
fn a_stage_takes_its_records_presented_late_from_its_copies() {
    within(|| {
        let name = FrameConsumerSettings::LATE_RESERVE_NAME;
        let (mut rig, output, generation, probe, start) =
            stage_written(name, LATE_RESERVE, true, OutputRedraw::Continuous);
        let consumer = inscribe(&mut rig, output, generation, Shape::of("scene"), start);
        *probe.late.locked() = vec![3, 5, 7];
        trial::play(&mut rig, start, 1..5);
        let seen = consumer.seen();
        let reserve = usize::try_from(LATE_RESERVE).unwrap_or(usize::MAX);
        assert_eq!(
            seen.late
                .iter()
                .find(|(len, _)| *len > 0)
                .map(|(len, _)| *len),
            Some(reserve),
            "the first image holds the reserve: {:?}",
            seen.late
        );
    });
}

/// The images before the motion is looked at: the delay of display settles, and no image shows
/// the start of the simulated time any more.
const SETTLING_IMAGES: usize = 60;

/// An entity at a constant speed, 120 steps and 90 images a second: where a consumer shows it, the
/// state before and the state of the step mixed by the fraction, goes on evenly from image to
/// image, but for what the delay of display may move in one image.
#[test]
fn a_constant_speed_is_shown_evenly_at_another_cadence() {
    within(|| {
        let (world, _, _) = scene_under(&l2_common::facts::test_rules(), 0, 1);
        let glides = [StepSystem::core(&GLIDE)];
        let (mut rig, _, start) = rig_playing(&FrameSettings::default(), &glides, world, false);
        let images = Rate::whole(90);
        let (output, generation, _) = add_stage_at(
            &mut rig,
            ("consumers_view", 90),
            true,
            OutputRedraw::Continuous,
            start,
        );
        let consumer = inscribe(&mut rig, output, generation, Shape::of("scene"), start);
        let period = u64::try_from(images.instant_ns(1)).unwrap_or(u64::MAX);
        // Two seconds: the instants the steps are due at and those of the images, in their order.
        let mut instants: Vec<u64> = (1..240)
            .map(|step| step * (STEP_120 + 1))
            .chain((1..180).map(|image| image * period))
            .collect();
        instants.sort_unstable();
        for at in instants {
            rig.settle(start.saturating_add(NanoDuration(at)));
        }
        let seen = consumer.seen();
        let shown: Vec<f64> = seen
            .instants
            .iter()
            .skip(SETTLING_IMAGES)
            .map(|instant| {
                let (tick, x) = seen
                    .poses
                    .iter()
                    .find(|(_, (clock, _))| clock.start <= instant.tau && instant.tau < clock.end)
                    .map(|(&tick, &(_, x))| (tick, x))
                    .unwrap_or_else(|| panic!("{instant:?} is in a step received"));
                let (_, before) = seen.poses[&(tick - 1)];
                before + (x - before) * f64::from(instant.fraction)
            })
            .collect();
        assert!(shown.len() > SETTLING_IMAGES, "enough images: {shown:?}");
        let even = GLIDE_METRES * 120.0 / 90.0;
        // What the delay may move in one image, and the rounding of the steps to a nanosecond.
        let slew = 1.0 / f64::from(FrameInterpolationSettings::DELAY_SLEW_FRACTION_DEFAULT);
        let most = GLIDE_METRES * (slew + 1.0e-4);
        for pair in shown.windows(2) {
            let [before, after] = pair else { continue };
            assert!(
                (after - before - even).abs() <= most,
                "{} for {even}: {shown:?}",
                after - before
            );
        }
    });
}

/// The history of the images says the delay, the fraction and the case of a stage that feeds a
/// consumer, and nothing of them while it had none.
#[test]
fn the_history_says_the_delay_once_a_consumer_is_fed() {
    within(|| {
        let (world, _, _) = scene(STILL);
        let (mut rig, _, start) = rig_of(world, false);
        let (output, generation, _) = add_consumers_view(&mut rig, OutputRedraw::Continuous, start);
        let (board, reader) = StatusBoard::new();
        let status = test_registry(&[&FRAME_SET], vec![Box::new(reader)])
            .unwrap_or_else(|said| panic!("{said}"));
        rig.conductor.set_status_board(Some(Box::new(board)));
        trial::play(&mut rig, start, 0..6);
        let read = || -> HistoryPage {
            result_now(
                &status,
                FrameHistoryReadCommand::NAME,
                r#"{"kind":"image"}"#,
            )
            .unwrap_or_else(|said: String| panic!("the history of the images: {said}"))
        };
        let alone = read();
        assert!(!alone.images.is_empty(), "images without a consumer");
        assert!(
            alone
                .images
                .iter()
                .all(|image| image.delay_ns.is_none() && image.fraction.is_none()),
            "nothing placed without a consumer: {alone:?}"
        );
        let now = start.saturating_add(NanoDuration(6 * STEP_120));
        let _consumer = inscribe(&mut rig, output, generation, Shape::of("scene"), now);
        trial::play(&mut rig, start, 7..24);
        let fed = read();
        let last = fed
            .images
            .last()
            .unwrap_or_else(|| panic!("an image fed: {fed:?}"));
        assert!(last.delay_ns.is_some_and(|delay| delay > 0), "{last:?}");
        assert!(last.fraction.is_some(), "{last:?}");
        assert_eq!(last.case, "measured");
    });
}

/// A stage that asks one image at each instant it is given, and keeps what each reports.
struct ReportingStage {
    asked: Option<Nanos>,
    reports: Arc<Mutex<Vec<ImageReport>>>,
}

impl OutputStage for ReportingStage {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        if self.asked.replace(now) == Some(now) {
            return None;
        }
        Some(ImageRequest {
            redraw: true,
            ..ImageRequest::at(now)
        })
    }

    fn next_due(&self) -> Option<Nanos> {
        None
    }

    fn rate(&self) -> Option<Rate> {
        None
    }

    fn image_done(&mut self, report: &ImageReport, _: &PublishedCopies) {
        self.reports.locked().push(*report);
    }

    fn redraw(&self) -> OutputRedraw {
        OutputRedraw::Continuous
    }
}

/// A consumer that panics in its call while told to.
struct PanickingConsumer {
    wants: ConsumerWants,
    reserve: ConsumerReserve,
    panics: Arc<AtomicBool>,
    /// The times it was told a complete publication was asked again for it.
    asked_again: Arc<AtomicU64>,
}

impl SlotConsumer for PanickingConsumer {
    fn wants(&self) -> &ConsumerWants {
        &self.wants
    }

    fn reserve(&mut self) -> &mut ConsumerReserve {
        &mut self.reserve
    }

    fn receive(&mut self, _: &SlotFeed<'_>) {
        assert!(
            !self.panics.load(Ordering::Acquire),
            "the consumer panics as told"
        );
    }

    fn publication_asked_again(&mut self) {
        self.asked_again.fetch_add(1, Ordering::AcqRel);
    }
}

/// A rig whose one stage draws at each step for a consumer that panics while told to.
struct PanickingRig {
    rig: Rig,
    start: Nanos,
    panics: Arc<AtomicBool>,
    asked_again: Arc<AtomicU64>,
    reports: Arc<Mutex<Vec<ImageReport>>>,
    _lease: ConsumerLease,
}

impl PanickingRig {
    fn new() -> Self {
        let (world, _, _) = scene(0);
        let (mut rig, _, start) = rig_of(world, false);
        let reports = Arc::new(Mutex::new(Vec::new()));
        let stage = ReportingStage {
            asked: None,
            reports: Arc::clone(&reports),
        };
        let mut head = exclusive_node("consumers.reported", MODULE, |_, input| {
            let image = l2_common::image(input);
            image.apply_settings();
            let instant = image.place_image();
            let _ = image.feed_consumers(instant);
            Ok(ExclusiveOutcome::Finish)
        });
        // A node of the stage itself: its panic fails the image, where a system is suspended.
        head.origin = NodeOrigin::Template;
        let spec = GraphSpec::new("consumers.reported", vec![head]);
        let graph = bound(&rig.scheduler, spec);
        let (output, generation) =
            rig.add_output(name_key("consumers_reported"), Box::new(stage), graph);
        let wants = ConsumerWants {
            key: ConsumerKey(name_key("scene")),
            module: MODULE,
            tracks: ConsumerTracks::All,
            placements: true,
            channels: ChannelRanks::new(),
        };
        let reserve = ConsumerReserve::new(&wants, NonZeroU32::MIN, NonZeroU32::MIN)
            .unwrap_or_else(|error| panic!("a reserve: {error}"));
        let panics = Arc::new(AtomicBool::new(false));
        let asked_again = Arc::new(AtomicU64::new(0));
        let consumer = PanickingConsumer {
            wants,
            reserve,
            panics: Arc::clone(&panics),
            asked_again: Arc::clone(&asked_again),
        };
        let Ok(mut lease) =
            rig.conductor
                .output_board()
                .add_consumer(output, generation, Box::new(consumer))
        else {
            panic!("the board takes the consumer");
        };
        rig.settle(start);
        assert_eq!(lease.state(), ConsumerState::Added);
        Self {
            rig,
            start,
            panics,
            asked_again,
            reports,
            _lease: lease,
        }
    }

    /// Plays the step `step`, the consumer panicking when `told`: what its images report, a fault of
    /// the consumer and a failure.
    fn step(&mut self, step: u64, told: bool) -> Vec<(bool, bool)> {
        self.panics.store(told, Ordering::Release);
        self.reports.locked().clear();
        trial::play(&mut self.rig, self.start, step..step + 1);
        self.reports
            .locked()
            .iter()
            .map(|report| (report.consumer_fault, report.failed))
            .collect()
    }
}

/// An image whose consumer panicked in its call says so in its report, that image alone.
#[test]
fn a_panic_of_a_consumer_is_said_in_the_report_of_its_image() {
    within(|| {
        let mut played = PanickingRig::new();
        for (step, told) in (1..4).zip([false, true, false]) {
            let said = played.step(step, told);
            assert_eq!(said, [(told, told)], "the image of the step {step}");
        }
    });
}

/// A consumer that missed steps is told once that its complete publication was asked again (request 250):
/// at the first image lost, not at those lost after it, each of which would ask a step on a paused
/// track; those are told together once an image feeds it; nothing more at rest. Fault to see failing:
/// the consumer never told (a paused track shows an old scene), or told at each loss.
#[test]
fn a_consumer_is_told_once_of_the_steps_it_missed() {
    within(|| {
        let mut played = PanickingRig::new();
        let told_after = [
            (false, 0),
            (true, 1),
            (false, 1),
            (false, 1),
            (true, 2),
            (true, 2),
            (true, 2),
            (false, 3),
            (false, 3),
        ];
        for (step, (panics, told)) in (1..).zip(told_after) {
            let _ = played.step(step, panics);
            let count = played.asked_again.load(Ordering::Acquire);
            assert_eq!(count, told, "after the step {step}");
        }
    });
}

/// While raised, the step of `a_stage_shown_again_gives_the_complete_publication_first` waits: the one
/// test whose track plays `HOLD_STEP`.
static STEP_HELD: AtomicBool = AtomicBool::new(false);

/// Holds the step while `STEP_HELD` is raised.
#[system(module = "consumers_test", always)]
fn hold_step(_: ResourceRead<'_, SimClock>) -> Result<(), EcsError> {
    held_while(&STEP_HELD);
    Ok(())
}

/// A window hidden then shown while steps go on: a lot of steps already gone as its first image
/// asks the complete publication says only what moved. The first step given to its consumer is the
/// complete publication, as at its inscription (request 313). Fault to see failing: the partial step given
/// before it, a scene whose entities moved meanwhile are out of their place.
#[test]
fn a_stage_shown_again_gives_the_complete_publication_first() {
    within(|| {
        // Each entity jumps at a step of its own: steps say what moved all along.
        const HOPS: u32 = 90;
        /// The step it is shown again at, hidden since long.
        const SHOWN: u64 = 50;
        let settings = FrameSettings {
            hidden_after_ms: 100,
            ..FrameSettings::default()
        };
        let (world, truth, _) = scene(HOPS);
        let systems = [StepSystem::core(&HOP), StepSystem::core(&HOLD_STEP)];
        let (mut rig, _, start) = rig_playing(&settings, &systems, world, false);
        let (output, generation, probe) = add_stage(
            &mut rig,
            "consumers_window",
            false,
            OutputRedraw::WhileAwake,
            start,
        );
        let consumer = inscribe(&mut rig, output, generation, Shape::of("scene"), start);
        trial::play(&mut rig, start, 0..10);
        probe.stalled.store(true, Ordering::Release);
        trial::play(&mut rig, start, 10..SHOWN);
        let before = consumer.seen().slots.len();
        // The step of the moment it is shown is out, and stays so until its first image left.
        let held = Lift::holding(&STEP_HELD);
        let now = start.saturating_add(NanoDuration(SHOWN * STEP_120));
        rig.cycle(now);
        assert_eq!(rig.conductor.in_flight(), 1, "the lot of the step is out");
        probe.stalled.store(false, Ordering::Release);
        let images = images_made(&rig, output);
        l2_common::wait_for("the first image", || {
            rig.cycle(now);
            images_made(&rig, output) > images
        });
        drop(held);
        trial::play(&mut rig, start, SHOWN..FIRST_HOP + u64::from(HOPS) + 10);
        let seen = consumer.seen();
        let first = seen
            .slots
            .get(before)
            .and_then(|slot| slot.completes.first());
        assert_eq!(first, Some(&true), "{:?}", seen.slots.get(before));
        assert_eq!(seen.rows, truth, "it holds every row");
    });
}
