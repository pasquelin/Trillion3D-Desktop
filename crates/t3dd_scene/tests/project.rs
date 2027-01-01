//! The tests of the projection and of the loading (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.11, §3.12, §3.15,
//! §3.18, §3.20, §12; lot scene-L4): a document made into entities by the scene node of a
//! track — handles reserved in slices under its budget, the batch filled off the frame,
//! applied group by group —; the same content each time it is projected, and in any world;
//! the same identities whatever the modules of the host; an unloading that touches only its
//! entities; a deferred subtree projected only when asked; a loading read block by block, the
//! same with one worker or several; nothing done, and nothing allocated, while nothing waits.

#![cfg(feature = "engine")]

#[path = "common/prepared.rs"]
mod prepared;

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use t3dd_base::test_support::allocations_of;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{HasErrorCode, NanoDuration, RawHandle, StableId, TickIndex, TrackId};
use t3dd_collections::{CONTENT_HASH_TEXT_BYTES, ContentHash};
use t3dd_command::JobPriority;
use t3dd_ecs::spatial::{
    GlobalPlacement, HierarchyDepth, HierarchyLinks, ParentLink, SPATIAL_RESOURCES, SPATIAL_TYPES,
};
use t3dd_ecs::test_support::test_rules;
use t3dd_ecs::{
    BatchOrigin, CellKey, Component, ComponentDecl, ComponentKey, ComponentSet, EntityHandle,
    FingerprintForm, FrozenTypes, OnTargetDestroyed, RelationDecl, RelationTargets, Role,
    TypeRegistry, World,
};
use t3dd_frame::clock::SimClock;
use t3dd_frame::service::{ServiceNode, ServicePlace, ServiceTemplate};
use t3dd_frame::step::STEP_RESOURCES;
use t3dd_reflect::value_as;
use t3dd_scene::compose::ResolveLimits;
use t3dd_scene::document::{
    Document, DocumentKey, DocumentLimits, DocumentRead, DocumentReading, DocumentWriter,
};
use t3dd_scene::format::syntax::{Blocks, CellBase, CellFingerprint, SceneText, cut_scene_text};
use t3dd_scene::format::{ReadReport, RecordReader, codes as format_codes};
use t3dd_scene::load::{
    DecodeSlices, IssueDocument, LoadAdmission, LoadJob, LoadReport, LoadRequest, ModulesNotHosted,
    estimate_peak,
};
use t3dd_scene::migrate::{
    BlockValue, MigrationError, MigrationRegistry, MigrationStep, StepAction,
};
use t3dd_scene::project::{
    AddRequest, ApplyProgress, CellContext, CellDelta, CellSource, FillJob, FillOrder,
    ProjectionError, ProjectionFinished, ProjectionMode, ProjectionOptions, SCENE_NODE,
    SCENE_RESOURCES, SceneNode, SceneService, SliceRecord, TrackWork, WorkNumber, WorkReturn,
    apply_pending, deposit, entity_of, has_work, install, project_cell, projected_len,
    record_slices, with_document,
};
use t3dd_scene::settings::{
    OnError, Resume, Reveal, SceneLoadSettingSets, SceneLoadSettings, StableIds,
};
use t3dd_tasks::{
    ExclusiveOutcome, JobHandle, JobSpawner, JobTraits, Scheduler, SchedulerConfig, SteppedJob,
    TaskError,
};
use t3dd_topology::CpuTopology;

use prepared::{filled, prepared};
use t3dd_scene::test_support::open_document;

use t3dd_base::test_support::{Lift, Outcome, TEST_PAUSE, TEST_WAIT_LIMIT, held_until};

// ---- the types of the tests ----

/// A crate: a label, a mass, and a reference to another object.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.crate")]
struct Crate {
    label: String,
    mass: f32,
    target: Option<RawHandle>,
}

impl Component for Crate {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Crate>().with_role(Role::Authored);
}

/// A mesh: what a client draws, and a server without a window does not take.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "render.mesh")]
struct Mesh {
    lod: u32,
}

impl Component for Mesh {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Mesh>().with_role(Role::Authored);
}

static TEST_TYPES: ComponentSet = ComponentSet {
    module: "test",
    components: &[Crate::DECL],
};

/// A tie between two objects: a type of link, which a batch carries as a link, not a column.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.tie")]
struct Tie {
    strength: f32,
}

impl Component for Tie {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Tie>()
        .with_role(Role::Authored)
        .with_relation(RelationDecl::unordered(
            RelationTargets::Many,
            OnTargetDestroyed::Remove,
        ));
}

static LINK_TYPES: ComponentSet = ComponentSet {
    module: "test",
    components: &[Tie::DECL],
};

/// Whether making a `Fragile` panics, as the code of a game in fault would.
static FRAGILE_BREAKS: AtomicBool = AtomicBool::new(false);

/// A component of a game whose starting value panics once asked to (`FRAGILE_BREAKS`).
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "test.fragile")]
struct Fragile {
    level: u32,
}

impl Default for Fragile {
    fn default() -> Self {
        assert!(
            !FRAGILE_BREAKS.load(Ordering::Acquire),
            "a component of the test breaks"
        );
        Self { level: 1 }
    }
}

impl Component for Fragile {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Fragile>().with_role(Role::Authored);
}

static FRAGILE_TYPES: ComponentSet = ComponentSet {
    module: "test",
    components: &[Fragile::DECL],
};

static RENDER_TYPES: ComponentSet = ComponentSet {
    module: "render",
    components: &[Mesh::DECL],
};

/// The test types, the spatial ones and `sets`, with the resources of the scene, frozen.
fn types_of(sets: &[&'static ComponentSet]) -> Outcome<FrozenTypes> {
    let mut registry = TypeRegistry::new();
    registry.declare(&SPATIAL_TYPES);
    registry.declare(&TEST_TYPES);
    for set in sets {
        registry.declare(set);
    }
    registry.declare_resources(&SPATIAL_RESOURCES);
    registry.declare_resources(&SCENE_RESOURCES);
    Ok(registry.freeze()?)
}

/// A world of the test types, the spatial ones and `sets`, with the state of the scene.
fn world_of(sets: &[&'static ComponentSet]) -> Outcome<World> {
    // Every world keeps its hierarchy, so that a parent can be given again.
    let mut world = World::new(&types_of(sets)?, &test_rules())?;
    install(&mut world)?;
    Ok(world)
}

/// A world of a client: the types of the image too.
fn world() -> Outcome<World> {
    world_of(&[&RENDER_TYPES])
}

/// Fixed (structure): the backlog of a world whose step a test sets.
const BACKLOG_TICKS: u32 = 16;

/// `world`, its step one nanosecond long: the world's own budget for a batch of a service,
/// a share of the step, is then spent after one group, each call of the node applies one.
fn tight(mut world: World) -> Outcome<World> {
    world.apply_step_facts(NanoDuration(1), BACKLOG_TICKS)?;
    Ok(world)
}

const TRACK: TrackId = TrackId::from_raw(1);

/// Budget enough for any passage of these tests.
const AMPLE: NanoDuration = NanoDuration(10_000_000_000);

/// No budget: each passage does the least it can.
const NONE: NanoDuration = NanoDuration(0);

fn id(low: u64) -> StableId {
    StableId::from_parts(0xdddd_0000_0000_0000, low)
}

const KEY: DocumentKey = DocumentKey(StableId::from_parts(0xdddd_0000_0000_0000, 1));

/// A floor, a crate on it that names a lamp, the lamp, and a mesh on the lamp; the crate
/// carries metadata.
const ROOM: &str = r#"format = "t3dd.scene.v1"
id = "dddd000000000000-0000000000000001"

[[object]]
id = "dddd000000000000-0000000000000010"
name = "Floor"
order = "a0"

[object."test.crate@1"]
label = "floor"
mass = 100.0

[[object]]
id = "dddd000000000000-0000000000000011"
name = "Box"
parent = "dddd000000000000-0000000000000010"
order = "a0"

[object.meta]
owner = "studio"

[object."test.crate@1"]
label = "box"
mass = 2.5
target = "dddd000000000000-0000000000000012"

[[object]]
id = "dddd000000000000-0000000000000012"
name = "Lamp"
order = "a1"

[object."render.mesh@1"]
lod = 2
"#;

/// `ROOM` with its box deferred, and a lid in the box.
fn deferred_room() -> String {
    ROOM.replace(
        "name = \"Box\"\nparent = \"dddd000000000000-0000000000000010\"\norder = \"a0\"\n",
        "name = \"Box\"\nparent = \"dddd000000000000-0000000000000010\"\norder = \"a0\"\nload = \"deferred\"\n",
    ) + "\n[[object]]\nid = \"dddd000000000000-0000000000000014\"\nname = \"Lid\"\nparent = \"dddd000000000000-0000000000000011\"\norder = \"a0\"\n\n[object.\"test.crate@1\"]\nlabel = \"lid\"\nmass = 0.5\n"
}

/// The objects of `ROOM`.
fn room_ids() -> [StableId; 3] {
    [id(0x10), id(0x11), id(0x12)]
}

/// A document of `count` crates side by side, each a group of its own.
fn many(count: u64) -> String {
    format!(
        "format = \"t3dd.scene.v1\"\nid = \"dddd000000000000-0000000000000001\"\n{}",
        crates(count)
    )
}

/// `count` crates side by side, the objects alone.
fn crates(count: u64) -> String {
    let mut text = String::new();
    for rank in 0..count {
        text.push_str(&format!(
            "\n[[object]]\nid = \"dddd000000000000-{:016x}\"\norder = \"a{rank}\"\n\n[object.\"test.crate@1\"]\nlabel = \"crate {rank}\"\nmass = {rank}.0\n",
            0x1000 + rank
        ));
    }
    text
}

/// The partial projection of `objects` of `ROOM`'s document, as the command would ask it.
fn add_request(objects: &[StableId]) -> AddRequest {
    AddRequest {
        document: KEY,
        objects: Arc::from(objects),
        migrations: Arc::new(MigrationRegistry::new()),
        document_limits: DocumentLimits::default(),
        resolve_limits: ResolveLimits::default(),
        options: options(ProjectionMode::Edit),
        max_reported_errors: SceneLoadSettings::MAX_REPORTED_ERRORS_DEFAULT,
        not_hosted: Arc::new(ModulesNotHosted::new()),
    }
}

/// How a test projects: edit, shown group by group.
fn options(mode: ProjectionMode) -> ProjectionOptions {
    ProjectionOptions::from_settings(&SceneLoadSettingSets::default(), mode, (false, false))
}

#[test]
fn the_options_follow_the_settings_of_the_track() {
    let mut settings = SceneLoadSettingSets::default();
    settings.load.reveal = Reveal::AtOnce;
    settings.load.resume = Resume::Never;
    settings.play.stable_ids = StableIds::Drop;
    let play = ProjectionOptions::from_settings(&settings, ProjectionMode::Play, (true, true));
    assert_eq!(play.reveal, Reveal::AtOnce);
    assert_eq!(play.resume, Resume::Never);
    assert_eq!(play.identities, StableIds::Drop);
    assert!(play.made_for_it && play.paused);
    assert_eq!(play.reserve_chunk, SceneLoadSettings::RESERVE_CHUNK_DEFAULT);
    // A document edited keeps its identities, whatever the setting of play.
    let edit = ProjectionOptions::from_settings(&settings, ProjectionMode::Edit, (false, false));
    assert_eq!(edit.identities, StableIds::Keep);
}

#[test]
fn a_document_played_without_identities_still_projects() -> Outcome {
    let mut settings = SceneLoadSettingSets::default();
    settings.play.stable_ids = StableIds::Drop;
    let mut world = world()?;
    let service = Inline::new()?;
    let options = ProjectionOptions::from_settings(&settings, ProjectionMode::Play, (true, false));
    project(&mut world, ROOM, options, &service)?;
    // Three entities, none with an identity; the track made for the document resumes at the
    // end (`scene.load.resume = at_end`).
    assert!(room_ids().iter().all(|id| world.find_stable(*id).is_none()));
    let finished = service.finished();
    let done = finished.first().ok_or("an end")?;
    assert_eq!(done.entities, 3);
    assert!(done.resume);
    Ok(())
}

/// What the host of the tests heard of the node, besides its ends.
#[derive(Default)]
struct Heard {
    cancelled: Vec<ProjectionFinished>,
    failed: Vec<(DocumentKey, ProjectionError)>,
    removed: Vec<(DocumentKey, u32)>,
}

/// The host of the tests: a batch is filled at once on the thread of the test, as the job
/// would, and its end kept for the next passage; a partial projection is prepared by a job of
/// a scheduler of one worker.
struct Inline {
    done: Mutex<Vec<ProjectionFinished>>,
    heard: Mutex<Heard>,
    /// How many times a filling was started, or started again.
    fills: AtomicU32,
    /// Whether the next fillings fail, as a job in fault would.
    fail_fill: AtomicBool,
    /// Whether the next preparations are stopped as soon as they are started.
    stop_prepare: AtomicBool,
    spawner: JobSpawner,
    kept: Kept,
    _scheduler: Scheduler,
}

impl Inline {
    fn new() -> Outcome<Self> {
        let scheduler = Scheduler::start(
            &SchedulerConfig::for_tests(1, 1),
            &CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)?,
        )?;
        Ok(Self {
            done: Mutex::new(Vec::new()),
            heard: Mutex::new(Heard::default()),
            fills: AtomicU32::new(0),
            fail_fill: AtomicBool::new(false),
            stop_prepare: AtomicBool::new(false),
            spawner: scheduler.job_spawner(),
            kept: Kept::default(),
            _scheduler: scheduler,
        })
    }

    fn finished(&self) -> Vec<ProjectionFinished> {
        self.done.locked().clone()
    }

    /// The works the fillings of the tests and the jobs gave back, taken.
    fn take_back(&self) -> Vec<TrackWork> {
        self.kept.back.locked().drain(..).collect()
    }
}

impl SceneService for Inline {
    fn prepare(&self, _track: TrackId, request: LoadRequest) {
        let job = LoadJob::new(request, Box::new(self.kept.clone()));
        if self.stop_prepare.load(Ordering::Acquire) {
            // A job dropped before its first step, as a scheduler that stops drops it: its
            // end is said by its drop, every time, without a race with its steps.
            self.kept.running.fetch_add(1, Ordering::AcqRel);
            drop(job);
            return;
        }
        let _ = self.kept.spawn(&self.spawner, Box::new(job));
    }

    fn cancelled(&self, _track: TrackId, finished: &ProjectionFinished) {
        self.heard.locked().cancelled.push(*finished);
    }

    fn failed(&self, _track: TrackId, document: DocumentKey, error: ProjectionError) {
        self.heard.locked().failed.push((document, error));
    }

    fn removed(&self, _track: TrackId, document: DocumentKey, entities: u32) {
        self.heard.locked().removed.push((document, entities));
    }

    fn fill(&self, _track: TrackId, order: FillOrder) {
        if self.fail_fill.load(Ordering::Acquire) {
            self.kept.back.locked().push(order.refused());
            return;
        }
        self.fills.fetch_add(1, Ordering::AcqRel);
        self.kept.back.locked().extend(filled(order));
    }

    fn finished(&self, _track: TrackId, finished: &ProjectionFinished, _report: &LoadReport) {
        self.done.locked().push(*finished);
    }
}

/// Fixed (structure): the most passages a test waits for a projection.
const PASSAGES_MOST: usize = 10_000;

/// Passes the node of `world` until nothing waits, the ends of the fillings deposited as the
/// boundary would: what each passage did.
fn settle(
    world: &mut World,
    service: &Inline,
    budget: NanoDuration,
) -> Outcome<Vec<ApplyProgress>> {
    let mut passages = Vec::new();
    for _ in 0..PASSAGES_MOST {
        let running = service.kept.running();
        for work in service.take_back() {
            deposit(world, work)?;
        }
        if has_work(world) {
            passages.push(apply_pending(TRACK, world, budget, service)?);
        } else if running {
            std::thread::sleep(TEST_PAUSE);
        } else {
            return Ok(passages);
        }
    }
    Err("the projection never settled".into())
}

/// Deposits the projection of `text` for the node of `world`: the number of its work.
fn queue(world: &mut World, text: &str, options: ProjectionOptions) -> Outcome<WorkNumber> {
    let work = prepared(text, world, options)?;
    Ok(deposit(world, TrackWork::Prepared(work))?)
}

/// Projects `text` into `world` and waits for its end.
fn project(
    world: &mut World,
    text: &str,
    options: ProjectionOptions,
    service: &Inline,
) -> Outcome<Vec<ApplyProgress>> {
    queue(world, text, options)?;
    settle(world, service, AMPLE)
}

/// A world with the room projected for editing, its box deferred, and the service that
/// prepared it.
fn deferred_room_opened() -> Outcome<(World, Inline)> {
    let mut world = world()?;
    let service = Inline::new()?;
    project(
        &mut world,
        &deferred_room(),
        options(ProjectionMode::Edit),
        &service,
    )?;
    Ok((world, service))
}

fn crate_key(world: &World) -> Outcome<ComponentKey> {
    Ok(world.types().key_of::<Crate>().ok_or("test.crate")?)
}

/// The crate of `entity`.
fn crate_of(world: &World, entity: EntityHandle) -> Outcome<Crate> {
    let value = world.read_reflected(entity, crate_key(world)?)?;
    Ok(value_as::<Crate>(&*value).ok_or("a crate")?.clone())
}

// ---- projection ----

#[test]
fn every_object_has_identity_in_world() -> Outcome {
    let mut world = world()?;
    let service = Inline::new()?;
    project(&mut world, ROOM, options(ProjectionMode::Edit), &service)?;
    assert_eq!(projected_len(&world, KEY), 3);
    for object in room_ids() {
        let entity = world
            .find_stable(object)
            .ok_or("each object has its identity")?;
        assert_eq!(entity_of(&world, KEY, object), Some(entity));
        assert_eq!(world.stable_id_of(entity)?, Some(object));
    }
    // The reference names the entity of its target, and the child its parent.
    let [floor, crate_box, lamp] = room_ids().map(|id| world.find_stable(id));
    let crate_box = crate_box.ok_or("the box")?;
    let target = crate_of(&world, crate_box)?.target;
    assert_eq!(target, lamp.map(EntityHandle::raw));
    let parent_key = world
        .types()
        .key_of::<ParentLink>()
        .ok_or("spatial.parent")?;
    let link = world.read_reflected(crate_box, parent_key)?;
    assert_eq!(
        value_as::<ParentLink>(&*link).map(|link| link.parent),
        floor
    );
    let finished = service.finished();
    assert_eq!(finished.len(), 1);
    assert_eq!(finished.first().map(|done| done.entities), Some(3));
    Ok(())
}

#[test]
fn meta_never_projected() -> Outcome {
    let mut world = world()?;
    let service = Inline::new()?;
    project(&mut world, ROOM, options(ProjectionMode::Edit), &service)?;
    // The box carries its identity, its name, its link to its parent and its crate, besides
    // what the world keeps of its hierarchy: its metadata, kept in the document, is no
    // component of the world.
    let crate_box = world.find_stable(id(0x11)).ok_or("the box")?;
    let types = world.types();
    let kept_by_the_world = [
        types.key_of::<HierarchyLinks>(),
        types.key_of::<HierarchyDepth>(),
        types.key_of::<GlobalPlacement>(),
    ];
    let carried: Vec<_> = types
        .keys()
        .filter(|key| world.has(crate_box, *key).unwrap_or(false))
        .filter(|key| !kept_by_the_world.contains(&Some(*key)))
        .map(|key| types.name_of(key))
        .collect();
    assert_eq!(carried.len(), 4, "{carried:?}");
    let mut text = String::new();
    let held = with_document(&world, KEY, &mut |document| {
        let _ = DocumentWriter::new().write_text(document, &mut text);
    });
    assert!(held, "the document lives in its world");
    assert!(
        text.contains("owner = \"studio\""),
        "the document keeps the metadata"
    );
    Ok(())
}

#[test]
fn reproject_gives_same_content() -> Outcome {
    let mut world = world()?;
    let service = Inline::new()?;
    project(&mut world, ROOM, options(ProjectionMode::Edit), &service)?;
    let first = world.fingerprint(FingerprintForm::Content)?;
    deposit(&mut world, TrackWork::Unload(KEY))?;
    settle(&mut world, &service, AMPLE)?;
    assert_eq!(projected_len(&world, KEY), 0);
    assert!(room_ids().iter().all(|id| world.find_stable(*id).is_none()));
    project(&mut world, ROOM, options(ProjectionMode::Edit), &service)?;
    assert_eq!(world.fingerprint(FingerprintForm::Content)?, first);
    Ok(())
}

#[test]
fn simulation_changes_not_saved() -> Outcome {
    let mut world = world()?;
    let service = Inline::new()?;
    project(&mut world, ROOM, options(ProjectionMode::Edit), &service)?;
    let crate_box = world.find_stable(id(0x11)).ok_or("the box")?;
    let mut moved = crate_of(&world, crate_box)?;
    moved.mass = 99.0;
    world.insert_reflected(crate_box, crate_key(&world)?, &moved)?;
    assert_eq!(crate_of(&world, crate_box)?.mass, 99.0);
    // The document is not touched: the world never writes it back on its own.
    let key = crate_key(&world)?;
    let mut mass = None;
    with_document(&world, KEY, &mut |document| {
        mass = document
            .find(id(0x11))
            .and_then(|slot| document.component(slot, key))
            .and_then(|value| value_as::<Crate>(value).map(|value| value.mass));
    });
    assert_eq!(mass, Some(2.5));
    Ok(())
}

#[test]
fn unload_touches_only_its_entities() -> Outcome {
    let mut world = world()?;
    let service = Inline::new()?;
    let other = ROOM
        .replace("dddd000000000000-", "eeee000000000000-")
        .replace("dddd", "eeee");
    project(&mut world, ROOM, options(ProjectionMode::Edit), &service)?;
    project(&mut world, &other, options(ProjectionMode::Play), &service)?;
    let others: Vec<EntityHandle> = [0x10, 0x11, 0x12]
        .iter()
        .filter_map(|low| world.find_stable(StableId::from_parts(0xeeee_0000_0000_0000, *low)))
        .collect();
    assert_eq!(others.len(), 3);
    let before = others
        .iter()
        .map(|entity| crate_of(&world, *entity).ok())
        .collect::<Vec<_>>();
    deposit(&mut world, TrackWork::Unload(KEY))?;
    let passages = settle(&mut world, &service, AMPLE)?;
    assert_eq!(
        passages
            .iter()
            .map(|passage| passage.destroyed)
            .sum::<u32>(),
        3
    );
    assert!(room_ids().iter().all(|id| world.find_stable(*id).is_none()));
    assert!(others.iter().all(|entity| world.contains(*entity)));
    let after = others
        .iter()
        .map(|entity| crate_of(&world, *entity).ok())
        .collect::<Vec<_>>();
    assert_eq!(before, after);
    Ok(())
}

#[test]
fn reserve_in_slices_under_budget() -> Outcome {
    let mut world = world()?;
    let service = Inline::new()?;
    let chunk = SceneLoadSettings::RESERVE_CHUNK_RANGE.start();
    let count = u64::from(*chunk) * 3 + 8;
    let mut options = options(ProjectionMode::Play);
    options.reserve_chunk = *chunk;
    queue(&mut world, &many(count), options)?;
    let passages = settle(&mut world, &service, NONE)?;
    // Without budget, each passage reserves one slice, then the batch goes to be filled.
    let reserved: Vec<u32> = passages
        .iter()
        .map(|passage| passage.reserved)
        .take_while(|reserved| *reserved > 0)
        .collect();
    assert_eq!(reserved, [*chunk, *chunk, *chunk, 8]);
    assert_eq!(
        passages.iter().map(|passage| passage.entities).sum::<u32>(),
        u32::try_from(count)?
    );
    Ok(())
}

#[test]
fn open_never_blocks_boundary() -> Outcome {
    // A projection shown group by group, without budget: each passage stops as soon as its
    // budget is spent, never past it by more than one group, and the work left is said.
    let mut world = tight(world()?)?;
    let service = Inline::new()?;
    queue(&mut world, &many(300), options(ProjectionMode::Play))?;
    let passages = settle(&mut world, &service, NONE)?;
    assert!(passages.len() > 300);
    assert!(passages.iter().all(|passage| passage.groups <= 1));
    let (last, before) = passages.split_last().ok_or("passages")?;
    assert!(
        before
            .iter()
            .all(|passage| passage.left || passage.reserved > 0)
    );
    assert_eq!(last.finished, 1);
    assert_eq!(
        passages.iter().map(|passage| passage.entities).sum::<u32>(),
        300
    );
    Ok(())
}

#[test]
fn at_once_stops_only_its_track() -> Outcome {
    let service = Inline::new()?;
    // A paused track takes the whole application in one passage, past its budget.
    let mut paused = world()?;
    let mut at_once = options(ProjectionMode::Play);
    at_once.reveal = Reveal::AtOnce;
    at_once.paused = true;
    let mut other = world()?;
    project(&mut other, ROOM, options(ProjectionMode::Edit), &service)?;
    let other_before = other.fingerprint(FingerprintForm::Layout)?;
    queue(&mut paused, &many(300), at_once)?;
    let passages = settle(&mut paused, &service, NONE)?;
    let applying: Vec<&ApplyProgress> = passages
        .iter()
        .filter(|passage| passage.entities > 0)
        .collect();
    assert_eq!(applying.len(), 1);
    assert_eq!(applying.first().map(|passage| passage.entities), Some(300));
    // The other track's world is not touched.
    assert_eq!(other.fingerprint(FingerprintForm::Layout)?, other_before);
    // Asked for a track that plays, the projection is shown group by group, and says so.
    let mut playing = world()?;
    let mut wanted = options(ProjectionMode::Play);
    wanted.reveal = Reveal::AtOnce;
    project(&mut playing, ROOM, wanted, &service)?;
    let last = service.finished();
    assert!(last.last().is_some_and(|done| done.reveal_downgraded));
    Ok(())
}

#[test]
fn replay_two_tracks_same_documents_and_worlds() -> Outcome {
    // The same document projected into two worlds gives the same worlds, handles included,
    // each time: the order of the rows depends only on the document.
    let service = Inline::new()?;
    let mut layouts = Vec::new();
    let mut contents = Vec::new();
    for _ in 0..2 {
        for mode in [ProjectionMode::Edit, ProjectionMode::Play] {
            let mut world = world()?;
            project(&mut world, ROOM, options(mode), &service)?;
            layouts.push(world.fingerprint(FingerprintForm::Layout)?);
            contents.push(world.fingerprint(FingerprintForm::Content)?);
        }
    }
    assert!(layouts.windows(2).all(|pair| pair.first() == pair.last()));
    assert!(contents.windows(2).all(|pair| pair.first() == pair.last()));
    Ok(())
}

#[test]
fn same_identities_any_composition() -> Outcome {
    // A server takes no module of the image; a client does. The same document gives the same
    // identities, and the same crates, references named by identity.
    let service = Inline::new()?;
    let mut server = world_of(&[])?;
    let mut client = world()?;
    project(&mut server, ROOM, options(ProjectionMode::Play), &service)?;
    project(&mut client, ROOM, options(ProjectionMode::Play), &service)?;
    for object in room_ids() {
        let on_server = server.find_stable(object).ok_or("on the server")?;
        let on_client = client.find_stable(object).ok_or("on the client")?;
        let named = |world: &World, entity| -> Outcome<Option<StableId>> {
            let target = crate_of(world, entity).ok().and_then(|value| value.target);
            Ok(match target {
                Some(raw) => world.stable_id_of(EntityHandle::from_raw(raw))?,
                None => None,
            })
        };
        assert_eq!(named(&server, on_server)?, named(&client, on_client)?);
        let labels = |world: &World, entity| crate_of(world, entity).ok().map(|value| value.label);
        assert_eq!(labels(&server, on_server), labels(&client, on_client));
    }
    // The mesh lives on the client only.
    let lamp = client.find_stable(id(0x12)).ok_or("the lamp")?;
    let mesh = client.types().key_of::<Mesh>().ok_or("render.mesh")?;
    assert!(client.has(lamp, mesh)?);
    Ok(())
}

#[test]
fn server_skips_client_only_modules_silently() -> Outcome {
    let server = world_of(&[])?;
    let migrations = MigrationRegistry::new();
    let text = format!(
        "{ROOM}\n[[object]]\nid = \"dddd000000000000-0000000000000013\"\norder = \"a2\"\n\n[object.\"audio.source@1\"]\nvolume = 1.0\n"
    );
    let (_, read) = open_document(&text, server.types(), &migrations)?;
    // The host does not take the image: its block is counted, not said; the sound, which
    // the host should take, is still said missing.
    let report = LoadReport::of(&read, &ModulesNotHosted::of(&["render"]), 1_000);
    assert_eq!(report.skipped_for_host, 1);
    let missing: Vec<&str> = report
        .detailed
        .iter()
        .filter(|issue| issue.code == format_codes::MODULE_MISSING)
        .map(|issue| issue.subject.as_str())
        .collect();
    assert_eq!(missing, ["audio.source"]);
    // Without the list, both are said.
    let report = LoadReport::of(&read, &ModulesNotHosted::new(), 1_000);
    assert_eq!(report.skipped_for_host, 0);
    assert_eq!(
        report
            .detailed
            .iter()
            .filter(|issue| issue.code == format_codes::MODULE_MISSING)
            .count(),
        2
    );
    Ok(())
}

#[test]
fn deferred_subtree_not_projected_until_added() -> Outcome {
    let text = ROOM.replace(
        "name = \"Box\"\nparent = \"dddd000000000000-0000000000000010\"\norder = \"a0\"\n",
        "name = \"Box\"\nparent = \"dddd000000000000-0000000000000010\"\norder = \"a0\"\nload = \"deferred\"\n",
    ) + "\n[[object]]\nid = \"dddd000000000000-0000000000000014\"\nname = \"Lid\"\nparent = \"dddd000000000000-0000000000000011\"\norder = \"a0\"\n\n[object.\"test.crate@1\"]\nlabel = \"lid\"\nmass = 0.5\n";
    let mut world = world()?;
    let service = Inline::new()?;
    project(&mut world, &text, options(ProjectionMode::Edit), &service)?;
    // The box and its lid wait; the floor and the lamp are there.
    assert!(world.find_stable(id(0x10)).is_some());
    assert!(world.find_stable(id(0x12)).is_some());
    assert!(world.find_stable(id(0x11)).is_none());
    assert!(world.find_stable(id(0x14)).is_none());
    deposit(
        &mut world,
        TrackWork::Add(Box::new(AddRequest {
            document: KEY,
            objects: Arc::from([id(0x11)]),
            ..add_request(&[id(0x11)])
        })),
    )?;
    settle(&mut world, &service, AMPLE)?;
    let floor = world.find_stable(id(0x10)).ok_or("the floor")?;
    let crate_box = world.find_stable(id(0x11)).ok_or("the box, added")?;
    let lid = world.find_stable(id(0x14)).ok_or("the lid, under it")?;
    assert_eq!(parent_of(&world, crate_box)?, Some(floor));
    assert_eq!(parent_of(&world, lid)?, Some(crate_box));
    // The box names the lamp, projected before it.
    assert_eq!(
        crate_of(&world, crate_box)?.target,
        world.find_stable(id(0x12)).map(EntityHandle::raw)
    );
    assert_eq!(projected_len(&world, KEY), 4);
    // Taken back out, with its lid; the rest stays.
    deposit(
        &mut world,
        TrackWork::Remove {
            document: KEY,
            objects: vec![id(0x11)],
        },
    )?;
    settle(&mut world, &service, AMPLE)?;
    assert!(!world.contains(crate_box));
    assert!(!world.contains(lid));
    assert!(world.contains(floor));
    assert_eq!(projected_len(&world, KEY), 2);
    Ok(())
}

#[test]
fn a_cancelled_projection_leaves_the_world_as_before() -> Outcome {
    let service = Inline::new()?;
    // Cancelled while its handles are reserved, while its batch is filled, while it is applied:
    // with slices of 64 for 200 objects, four passages reserve, the fourth sends the batch to
    // be filled, and each passage after applies one group.
    for passages_before_cancel in [1_usize, 4, 10] {
        let mut world = tight(world()?)?;
        let mut small = options(ProjectionMode::Edit);
        small.reserve_chunk = *SceneLoadSettings::RESERVE_CHUNK_RANGE.start();
        let number = queue(&mut world, &many(200), small)?;
        for _ in 0..passages_before_cancel {
            for work in service.take_back() {
                deposit(&mut world, work)?;
            }
            apply_pending(TRACK, &mut world, NONE, &service)?;
        }
        deposit(&mut world, TrackWork::Cancel(number))?;
        let passages = settle(&mut world, &service, AMPLE)?;
        let destroyed: u32 = passages.iter().map(|passage| passage.destroyed).sum();
        // Only a projection being applied had made entities, all taken back out.
        assert_eq!(destroyed > 0, passages_before_cancel == 10);
        assert_eq!(projected_len(&world, KEY), 0);
        assert_eq!(
            world.fingerprint(FingerprintForm::Content)?,
            world_of(&[&RENDER_TYPES])?.fingerprint(FingerprintForm::Content)?
        );
        assert!(!with_document(&world, KEY, &mut |_| ()), "not open");
        // No handle stays reserved in the table of the entities.
        assert_eq!(world.status()?.reserved, 0);
    }
    assert!(service.finished().iter().all(|done| done.cancelled));
    Ok(())
}

#[test]
fn an_identity_the_world_holds_is_not_made_twice() -> Outcome {
    let mut world = world()?;
    let service = Inline::new()?;
    project(&mut world, ROOM, options(ProjectionMode::Edit), &service)?;
    // Another document whose objects carry the same identities: none is made twice.
    let twin = ROOM.replace(
        "id = \"dddd000000000000-0000000000000001\"",
        "id = \"dddd000000000000-0000000000000002\"",
    );
    project(&mut world, &twin, options(ProjectionMode::Play), &service)?;
    let last = service.finished();
    let second = last.last().ok_or("a second projection")?;
    assert_eq!(second.identities_refused, 3);
    assert_eq!(second.refused, 3);
    assert_eq!(second.entities, 0);
    // No handle of a row refused stays in the map of the twin.
    let twin_key = DocumentKey(StableId::from_parts(0xdddd_0000_0000_0000, 2));
    assert_eq!(projected_len(&world, twin_key), 0);
    assert_eq!(world.status()?.reserved, 0);
    Ok(())
}

#[test]
fn a_document_already_projected_is_refused_whole() -> Outcome {
    let mut world = world()?;
    let service = Inline::new()?;
    project(&mut world, ROOM, options(ProjectionMode::Edit), &service)?;
    let before = world.fingerprint(FingerprintForm::Layout)?;
    project(&mut world, ROOM, options(ProjectionMode::Play), &service)?;
    let codes: Vec<_> = service
        .heard
        .locked()
        .failed
        .iter()
        .map(|(document, error)| (*document, error.code()))
        .collect();
    assert_eq!(
        codes,
        [(KEY, t3dd_scene::project::codes::ALREADY_PROJECTED)]
    );
    assert_eq!(world.fingerprint(FingerprintForm::Layout)?, before);
    assert_eq!(world.status()?.reserved, 0);
    Ok(())
}

#[test]
fn an_empty_document_made_for_its_track_resumes_it() -> Outcome {
    // The one rule of the resume holds for a document without an object too.
    let empty = "format = \"t3dd.scene.v1\"\nid = \"dddd000000000000-0000000000000001\"\n";
    for (mode, made_for_it, resumes) in [
        (ProjectionMode::Play, true, true),
        (ProjectionMode::Play, false, false),
        (ProjectionMode::Edit, true, false),
    ] {
        let mut world = world()?;
        let service = Inline::new()?;
        let options = ProjectionOptions::from_settings(
            &SceneLoadSettingSets::default(),
            mode,
            (made_for_it, false),
        );
        project(&mut world, empty, options, &service)?;
        let finished = service.finished();
        assert_eq!(finished.first().map(|done| done.resume), Some(resumes));
        assert_eq!(finished.first().map(|done| done.entities), Some(0));
    }
    Ok(())
}

#[test]
fn every_end_is_said() -> Outcome {
    let mut world = world()?;
    let service = Inline::new()?;
    // A part of a document this world does not edit: refused.
    deposit(
        &mut world,
        TrackWork::Add(Box::new(add_request(&[id(0x11)]))),
    )?;
    settle(&mut world, &service, AMPLE)?;
    // A document played here: projected, then a removal refused, then unloaded.
    project(&mut world, ROOM, options(ProjectionMode::Play), &service)?;
    deposit(
        &mut world,
        TrackWork::Remove {
            document: KEY,
            objects: vec![id(0x10)],
        },
    )?;
    settle(&mut world, &service, AMPLE)?;
    assert_eq!(
        projected_len(&world, KEY),
        3,
        "a removal refused changes nothing"
    );
    deposit(&mut world, TrackWork::Unload(KEY))?;
    settle(&mut world, &service, AMPLE)?;
    // A filling that fails off the frame: its handles given back, the fault said.
    service.fail_fill.store(true, Ordering::Release);
    project(&mut world, ROOM, options(ProjectionMode::Play), &service)?;
    service.fail_fill.store(false, Ordering::Release);
    // A projection cancelled while its handles are reserved.
    let mut small = options(ProjectionMode::Play);
    small.reserve_chunk = *SceneLoadSettings::RESERVE_CHUNK_RANGE.start();
    let number = queue(&mut world, &many(200), small)?;
    apply_pending(TRACK, &mut world, NONE, &service)?;
    deposit(&mut world, TrackWork::Cancel(number))?;
    settle(&mut world, &service, AMPLE)?;
    let heard = service.heard.locked();
    let failed: Vec<_> = heard.failed.iter().map(|(_, error)| error.code()).collect();
    assert_eq!(
        failed,
        [
            t3dd_scene::project::codes::WRONG_TRACK,
            t3dd_scene::project::codes::WRONG_TRACK,
            t3dd_scene::project::codes::LOAD_FAILED,
        ]
    );
    assert_eq!(heard.removed.as_slice(), [(KEY, 3)]);
    assert_eq!(heard.cancelled.len(), 1);
    drop(heard);
    assert_eq!(service.finished().len(), 1);
    assert_eq!(world.status()?.reserved, 0);
    assert_eq!(world.status()?.entities, 0);
    Ok(())
}

/// A batch filled and then cancelled gives its handles back by slices, one passage of a spent
/// budget after the other, never all of them in one.
#[test]
fn a_cancelled_batch_goes_back_by_slices() -> Outcome {
    let service = Inline::new()?;
    let mut world = tight(world()?)?;
    let mut small = options(ProjectionMode::Edit);
    small.reserve_chunk = *SceneLoadSettings::RESERVE_CHUNK_RANGE.start();
    let number = queue(&mut world, &many(200), small)?;
    // Four slices of 64 reserve the 200 handles; the last passage has the batch filled.
    for _ in 0..4 {
        apply_pending(TRACK, &mut world, NONE, &service)?;
    }
    assert_eq!(world.status()?.reserved, 200);
    deposit(&mut world, TrackWork::Cancel(number))?;
    for work in service.take_back() {
        deposit(&mut world, work)?;
    }
    let mut left = Vec::new();
    while has_work(&world) && left.len() < PASSAGES_MOST {
        apply_pending(TRACK, &mut world, NONE, &service)?;
        left.push(world.status()?.reserved);
    }
    left.dedup();
    assert_eq!(left, [136, 72, 8, 0]);
    Ok(())
}

#[test]
fn add_then_cancel_leaves_nothing() -> Outcome {
    let (mut world, service) = deferred_room_opened()?;
    let before = world.fingerprint(FingerprintForm::Layout)?;
    // Cancelled while the job of the background prepares it, then once its handles are
    // being reserved: nothing made, nothing reserved, and the objects stay deferred.
    for passages in [0_usize, 1] {
        let number = deposit(
            &mut world,
            TrackWork::Add(Box::new(add_request(&[id(0x11)]))),
        )?;
        apply_pending(TRACK, &mut world, AMPLE, &service)?;
        for _ in 0..passages {
            assert!(
                wait_until(|| !service.kept.running()),
                "the job of the background ends"
            );
            for work in service.take_back() {
                deposit(&mut world, work)?;
            }
            apply_pending(TRACK, &mut world, NONE, &service)?;
        }
        deposit(&mut world, TrackWork::Cancel(number))?;
        settle(&mut world, &service, AMPLE)?;
        assert!(world.find_stable(id(0x11)).is_none());
        assert_eq!(projected_len(&world, KEY), 2);
        assert_eq!(world.status()?.reserved, 0);
        assert_eq!(world.fingerprint(FingerprintForm::Layout)?, before);
    }
    assert_eq!(service.heard.locked().cancelled.len(), 2);
    // Asked again, the objects come.
    deposit(
        &mut world,
        TrackWork::Add(Box::new(add_request(&[id(0x11)]))),
    )?;
    settle(&mut world, &service, AMPLE)?;
    assert!(world.find_stable(id(0x11)).is_some());
    assert!(world.find_stable(id(0x14)).is_some());
    Ok(())
}

#[test]
fn a_removal_walks_only_what_it_removes() -> Outcome {
    // A large model: a removal of one small part destroys that part alone, and the work of
    // the node is that of the part, whatever the size of the document.
    let mut world = world()?;
    let service = Inline::new()?;
    let text = format!("{}{}", deferred_room(), crates(2_000));
    project(&mut world, &text, options(ProjectionMode::Edit), &service)?;
    deposit(
        &mut world,
        TrackWork::Add(Box::new(add_request(&[id(0x11)]))),
    )?;
    settle(&mut world, &service, AMPLE)?;
    let total = projected_len(&world, KEY);
    deposit(
        &mut world,
        TrackWork::Remove {
            document: KEY,
            objects: vec![id(0x11)],
        },
    )?;
    let passages = settle(&mut world, &service, AMPLE)?;
    // Two entities destroyed, one end said.
    assert_eq!(
        passages.iter().map(|passage| passage.work()).sum::<u32>(),
        3
    );
    assert_eq!(projected_len(&world, KEY), total - 2);
    assert_eq!(service.heard.locked().removed.last(), Some(&(KEY, 2)));
    Ok(())
}

#[test]
fn asking_a_part_costs_the_node_the_same_whatever_the_document() -> Outcome {
    // The node takes counted references to the frozen versions of the document, never a copy:
    // what it allocates to start a partial projection does not grow with the document.
    let mut counts = Vec::new();
    for size in [2_000_u64, 20_000] {
        let mut world = world()?;
        let service = Inline::new()?;
        let text = format!("{}{}", deferred_room(), crates(size));
        project(&mut world, &text, options(ProjectionMode::Edit), &service)?;
        deposit(
            &mut world,
            TrackWork::Add(Box::new(add_request(&[id(0x11)]))),
        )?;
        let mut outcome = Ok(ApplyProgress::default());
        let counted = allocation_counter::measure(|| {
            outcome = apply_pending(TRACK, &mut world, AMPLE, &service);
        });
        outcome?;
        counts.push((counted.count_total, counted.bytes_total));
        settle(&mut world, &service, AMPLE)?;
        assert!(world.find_stable(id(0x14)).is_some());
    }
    assert_eq!(counts.first(), counts.last());
    Ok(())
}

#[test]
fn a_fault_of_the_world_while_reserving_is_said_and_leaves_nothing() -> Outcome {
    // A table of entities of the least room the setting admits: a document of more objects
    // fills it, and the reservation fails.
    let mut registry = TypeRegistry::new();
    registry.declare(&SPATIAL_TYPES);
    registry.declare(&TEST_TYPES);
    registry.declare_resources(&SPATIAL_RESOURCES);
    registry.declare_resources(&SCENE_RESOURCES);
    let mut rules = test_rules();
    rules.entity_max = *t3dd_ecs::settings::EcsEntitySettings::MAX_RANGE.start();
    let mut world = World::new(&registry.freeze()?, &rules)?;
    install(&mut world)?;
    let service = Inline::new()?;
    let count = u64::from(rules.entity_max) + 100;
    project(
        &mut world,
        &many(count),
        options(ProjectionMode::Play),
        &service,
    )?;
    let heard = service.heard.locked();
    assert_eq!(heard.failed.len(), 1);
    assert!(service.finished().is_empty());
    drop(heard);
    assert_eq!(world.status()?.reserved, 0);
    assert_eq!(world.status()?.entities, 0);
    Ok(())
}

#[test]
fn a_fault_of_the_world_while_applying_is_said_and_leaves_nothing() -> Outcome {
    // The types of the world change while a batch is applied in part: the rest is refused,
    // what was made is taken back out, what was reserved given back, the fault said.
    let mut world = tight(world()?)?;
    let service = Inline::new()?;
    queue(&mut world, &many(50), options(ProjectionMode::Play))?;
    let mut applied = 0;
    for _ in 0..PASSAGES_MOST {
        for work in service.take_back() {
            deposit(&mut world, work)?;
        }
        applied = apply_pending(TRACK, &mut world, NONE, &service)?.entities;
        if applied > 0 {
            break;
        }
    }
    assert!(applied > 0, "a part of the batch is applied");
    let mut registry = TypeRegistry::new();
    registry.declare(&SPATIAL_TYPES);
    registry.declare(&TEST_TYPES);
    registry.declare(&RENDER_TYPES);
    registry.declare(&LINK_TYPES);
    registry.declare_resources(&SPATIAL_RESOURCES);
    registry.declare_resources(&SCENE_RESOURCES);
    world.rekey(&registry.freeze()?)?;
    settle(&mut world, &service, AMPLE)?;
    let codes: Vec<_> = service
        .heard
        .locked()
        .failed
        .iter()
        .map(|(_, error)| error.code())
        .collect();
    assert_eq!(codes, [t3dd_ecs::codes::TYPES_CHANGED]);
    assert!(service.finished().is_empty());
    assert_eq!(world.status()?.reserved, 0);
    assert_eq!(world.status()?.entities, 0);
    Ok(())
}

#[test]
fn a_failed_preparation_frees_the_track() -> Outcome {
    // The preparation of a partial projection stops before its end: the node hears it, says
    // the fault, and the next work of the track starts.
    let (mut world, service) = deferred_room_opened()?;
    service.stop_prepare.store(true, Ordering::Release);
    deposit(
        &mut world,
        TrackWork::Add(Box::new(add_request(&[id(0x11)]))),
    )?;
    settle(&mut world, &service, AMPLE)?;
    service.stop_prepare.store(false, Ordering::Release);
    let codes: Vec<_> = service
        .heard
        .locked()
        .failed
        .iter()
        .map(|(document, error)| (*document, error.code()))
        .collect();
    assert_eq!(codes, [(KEY, t3dd_scene::project::codes::LOAD_FAILED)]);
    assert!(world.find_stable(id(0x11)).is_none());
    deposit(&mut world, TrackWork::Unload(KEY))?;
    settle(&mut world, &service, AMPLE)?;
    assert_eq!(service.heard.locked().removed.as_slice(), [(KEY, 2)]);
    Ok(())
}

#[test]
fn a_whole_projection_never_answers_an_addition() -> Outcome {
    // A whole projection of the document arrives while an addition to it waits for its
    // preparation: it waits its turn, and is refused once the addition is done; each end is
    // said once, and no entity is made twice.
    let (mut world, service) = deferred_room_opened()?;
    deposit(
        &mut world,
        TrackWork::Add(Box::new(add_request(&[id(0x11)]))),
    )?;
    apply_pending(TRACK, &mut world, AMPLE, &service)?;
    queue(&mut world, &deferred_room(), options(ProjectionMode::Play))?;
    settle(&mut world, &service, AMPLE)?;
    assert_eq!(
        service.finished().len(),
        2,
        "the projection and the addition"
    );
    let codes: Vec<_> = service
        .heard
        .locked()
        .failed
        .iter()
        .map(|(_, error)| error.code())
        .collect();
    assert_eq!(codes, [t3dd_scene::project::codes::ALREADY_PROJECTED]);
    assert_eq!(projected_len(&world, KEY), 4);
    assert_eq!(world.status()?.entities, 4);
    assert_eq!(world.status()?.reserved, 0);
    Ok(())
}

/// Takes `objects` of `ROOM`'s document out of `world`, and waits for the end.
fn remove(world: &mut World, service: &Inline, objects: &[StableId]) -> Outcome {
    deposit(
        world,
        TrackWork::Remove {
            document: KEY,
            objects: objects.to_vec(),
        },
    )?;
    settle(world, service, AMPLE)?;
    Ok(())
}

/// Projects `objects` of `ROOM`'s document into `world` on demand, and waits for the end.
fn add(world: &mut World, service: &Inline, objects: &[StableId]) -> Outcome {
    deposit(world, TrackWork::Add(Box::new(add_request(objects))))?;
    settle(world, service, AMPLE)?;
    Ok(())
}

#[test]
fn an_object_projected_before_its_parent_goes_with_it() -> Outcome {
    // The floor taken out, the box asked on its own waits in the map for its parent; the
    // floor asked again adopts it, and the box goes when the floor goes.
    let (mut world, service) = deferred_room_opened()?;
    remove(&mut world, &service, &[id(0x10)])?;
    assert!(world.find_stable(id(0x10)).is_none());
    add(&mut world, &service, &[id(0x11)])?;
    add(&mut world, &service, &[id(0x10)])?;
    for object in [0x10, 0x11, 0x14] {
        assert!(world.find_stable(id(object)).is_some(), "{object:x} made");
    }
    remove(&mut world, &service, &[id(0x10)])?;
    for object in [0x10, 0x11, 0x14] {
        assert!(world.find_stable(id(object)).is_none(), "{object:x} gone");
    }
    assert_eq!(projected_len(&world, KEY), 1, "the lamp alone");
    assert_eq!(world.status()?.entities, 1);
    Ok(())
}

#[test]
fn an_object_removed_is_deferred_again() -> Outcome {
    // The lid is deferred in a deferred box: asked on its own, it is not made, its box being
    // out of the world; taken out, it is no longer asked — the box asked then comes without it.
    let text = deferred_room().replace(
        "name = \"Lid\"\nparent = \"dddd000000000000-0000000000000011\"\norder = \"a0\"\n",
        "name = \"Lid\"\nparent = \"dddd000000000000-0000000000000011\"\norder = \"a0\"\nload = \"deferred\"\n",
    );
    let mut world = world()?;
    let service = Inline::new()?;
    project(&mut world, &text, options(ProjectionMode::Edit), &service)?;
    add(&mut world, &service, &[id(0x14)])?;
    assert!(world.find_stable(id(0x14)).is_none());
    remove(&mut world, &service, &[id(0x14)])?;
    add(&mut world, &service, &[id(0x11)])?;
    assert!(world.find_stable(id(0x11)).is_some());
    assert!(
        world.find_stable(id(0x14)).is_none(),
        "the lid is deferred again"
    );
    assert_eq!(projected_len(&world, KEY), 3);
    Ok(())
}

/// `ROOM` with a lid in its box: the floor, the box, the lid.
fn room_with_lid() -> String {
    format!(
        "{ROOM}\n[[object]]\nid = \"dddd000000000000-0000000000000014\"\nname = \"Lid\"\nparent = \"dddd000000000000-0000000000000011\"\norder = \"a0\"\n\n[object.\"test.crate@1\"]\nlabel = \"lid\"\nmass = 0.5\n"
    )
}

/// Projects `text` for edit into `world`, the handle of its box given back before its batch is
/// applied: the world refuses the box.
fn project_refusing_the_box(world: &mut World, text: &str, service: &Inline) -> Outcome {
    queue(world, text, options(ProjectionMode::Edit))?;
    apply_pending(TRACK, world, AMPLE, service)?;
    for work in service.take_back() {
        if let TrackWork::Filled(filled) = &work {
            let crate_box = filled.made.entity(id(0x11)).ok_or("the box reserved")?;
            assert_eq!(world.cancel_reserved(&[crate_box])?, 1);
        }
        deposit(world, work)?;
    }
    settle(world, service, AMPLE)?;
    Ok(())
}

/// The parent the world gives `entity`.
fn parent_of(world: &World, entity: EntityHandle) -> Outcome<Option<EntityHandle>> {
    let key = world
        .types()
        .key_of::<ParentLink>()
        .ok_or("spatial.parent")?;
    let link = world.read_reflected(entity, key)?;
    Ok(value_as::<ParentLink>(&*link).map(|link| link.parent))
}

#[test]
fn a_row_the_world_refuses_keeps_what_lies_under_it() -> Outcome {
    // The box, between the floor and its lid, is refused by the world (its handle no longer
    // reserved when its batch is applied): the lid lives, and goes when the floor goes.
    let mut world = world()?;
    let service = Inline::new()?;
    project_refusing_the_box(&mut world, &room_with_lid(), &service)?;
    let done = *service.finished().first().ok_or("an end")?;
    assert_eq!(done.refused, 1);
    assert_eq!(done.entities, 3);
    assert!(world.find_stable(id(0x11)).is_none(), "the box refused");
    assert!(world.find_stable(id(0x14)).is_some(), "the lid made");
    assert_eq!(projected_len(&world, KEY), 3);
    assert_eq!(entity_of(&world, KEY, id(0x11)), None);
    remove(&mut world, &service, &[id(0x10)])?;
    assert!(world.find_stable(id(0x10)).is_none());
    assert!(
        world.find_stable(id(0x14)).is_none(),
        "the lid went with the floor, through the box refused"
    );
    assert_eq!(projected_len(&world, KEY), 1, "the lamp alone");
    assert_eq!(world.status()?.entities, 1);
    // Unloaded, the rest goes; nothing is left reserved.
    deposit(&mut world, TrackWork::Unload(KEY))?;
    settle(&mut world, &service, AMPLE)?;
    assert_eq!(world.status()?.entities, 0);
    assert_eq!(world.status()?.reserved, 0);
    Ok(())
}

#[test]
fn a_row_the_world_refused_can_be_asked_again() -> Outcome {
    // The box refused by the world stays a mark: asked again, it is made under its floor, and
    // the lid, which lived under the mark, is linked to the new box; the map and the world
    // agree, and the floor taken out takes everything under it.
    let mut world = world()?;
    let service = Inline::new()?;
    project_refusing_the_box(&mut world, &room_with_lid(), &service)?;
    assert!(world.find_stable(id(0x11)).is_none(), "the box refused");
    add(&mut world, &service, &[id(0x11)])?;
    let [floor, crate_box, lid] = [0x10, 0x11, 0x14].map(|object| world.find_stable(id(object)));
    let (floor, crate_box, lid) = (
        floor.ok_or("the floor")?,
        crate_box.ok_or("the box asked again")?,
        lid.ok_or("the lid")?,
    );
    for (object, entity) in [(0x10, floor), (0x11, crate_box), (0x14, lid)] {
        assert_eq!(
            entity_of(&world, KEY, id(object)),
            Some(entity),
            "{object:x}"
        );
    }
    assert_eq!(parent_of(&world, crate_box)?, Some(floor));
    assert_eq!(
        parent_of(&world, lid)?,
        Some(crate_box),
        "the lid under the new box"
    );
    assert_eq!(projected_len(&world, KEY), 4);
    remove(&mut world, &service, &[id(0x10)])?;
    for entity in [floor, crate_box, lid] {
        assert!(!world.contains(entity));
    }
    assert_eq!(projected_len(&world, KEY), 1, "the lamp alone");
    assert_eq!(world.status()?.entities, 1);
    assert_eq!(world.status()?.reserved, 0);
    Ok(())
}

/// `ROOM` with three lids in its box, in this order.
fn room_with_lids() -> String {
    let mut text = String::from(ROOM);
    for (rank, object) in [0x14_u64, 0x15, 0x16].into_iter().enumerate() {
        text.push_str(&format!(
            "\n[[object]]\nid = \"dddd000000000000-{object:016x}\"\nname = \"Lid {rank}\"\nparent = \"dddd000000000000-0000000000000011\"\norder = \"a{rank}\"\n\n[object.\"test.crate@1\"]\nlabel = \"lid {rank}\"\nmass = 0.5\n"
        ));
    }
    text
}

/// The identities of the children of `parent`, in the order the world keeps them.
fn children_of(world: &World, parent: EntityHandle) -> Outcome<Vec<Option<StableId>>> {
    let mut children = Vec::new();
    world.for_each_child(parent, &mut |child, _| children.push(child))?;
    Ok(children
        .into_iter()
        .map(|child| world.stable_id_of(child).ok().flatten())
        .collect())
}

#[test]
fn a_mark_asked_again_links_its_children_across_passages() -> Outcome {
    // The box refused, with three lids under it, then asked again with no budget: the linking
    // of the lids goes on over several passages, and the projection stays partial — one
    // document, its map whole, each lid under the new box, in the order a projection without
    // refusal gives.
    let text = room_with_lids();
    let lids = [0x14, 0x15, 0x16].map(id);
    let mut reference = world()?;
    project(
        &mut reference,
        &text,
        options(ProjectionMode::Edit),
        &Inline::new()?,
    )?;
    let order = children_of(
        &reference,
        reference.find_stable(id(0x11)).ok_or("the box")?,
    )?;
    let mut world = world()?;
    let service = Inline::new()?;
    project_refusing_the_box(&mut world, &text, &service)?;
    deposit(
        &mut world,
        TrackWork::Add(Box::new(add_request(&[id(0x11)]))),
    )?;
    let passages = settle(&mut world, &service, NONE)?;
    assert!(passages.len() > 3, "the linking took several passages");
    let crate_box = world.find_stable(id(0x11)).ok_or("the box asked again")?;
    let done = *service.finished().last().ok_or("an end")?;
    assert_eq!(done.entities, 1, "the box alone made");
    assert_eq!(projected_len(&world, KEY), 6);
    for lid in lids {
        let entity = world.find_stable(lid).ok_or("a lid")?;
        assert_eq!(entity_of(&world, KEY, lid), Some(entity));
        assert_eq!(parent_of(&world, entity)?, Some(crate_box));
    }
    assert_eq!(children_of(&world, crate_box)?, order);
    // One document: unloaded, nothing of it is left.
    deposit(&mut world, TrackWork::Unload(KEY))?;
    settle(&mut world, &service, AMPLE)?;
    assert_eq!(projected_len(&world, KEY), 0);
    assert!(
        !with_document(&world, KEY, &mut |_| ()),
        "no second document"
    );
    assert_eq!(world.status()?.entities, 0);
    assert_eq!(world.status()?.reserved, 0);
    Ok(())
}

#[test]
fn a_work_cancelled_before_it_begins_launches_nothing() -> Outcome {
    // An addition and its cancellation deposited together: the cancellation is said, no job
    // of the background is launched, nothing is reserved.
    let (mut world, service) = deferred_room_opened()?;
    let number = deposit(
        &mut world,
        TrackWork::Add(Box::new(add_request(&[id(0x11)]))),
    )?;
    deposit(&mut world, TrackWork::Cancel(number))?;
    apply_pending(TRACK, &mut world, AMPLE, &service)?;
    assert!(!service.kept.running(), "no job launched");
    assert!(!has_work(&world));
    assert_eq!(service.heard.locked().cancelled.len(), 1);
    assert!(world.find_stable(id(0x11)).is_none());
    assert_eq!(world.status()?.reserved, 0);
    Ok(())
}

#[test]
fn an_addition_after_a_rekeying_takes_the_new_types() -> Outcome {
    // The world takes a module more after the document is open: the objects asked then are
    // planned under the types of the day.
    let (mut world, service) = deferred_room_opened()?;
    let types = types_of(&[&RENDER_TYPES, &LINK_TYPES])?;
    world.rekey(&types)?;
    add(&mut world, &service, &[id(0x11)])?;
    let crate_box = world.find_stable(id(0x11)).ok_or("the box, added")?;
    assert_eq!(crate_of(&world, crate_box)?.label, "box");
    assert!(world.find_stable(id(0x14)).is_some(), "the lid under it");
    Ok(())
}

#[test]
fn a_cancellation_names_its_work() -> Outcome {
    // An addition waits for its preparation; a whole projection of the same document comes,
    // and its cancellation: the addition is not the work cancelled, and ends.
    let (mut world, service) = deferred_room_opened()?;
    deposit(
        &mut world,
        TrackWork::Add(Box::new(add_request(&[id(0x11)]))),
    )?;
    apply_pending(TRACK, &mut world, AMPLE, &service)?;
    let whole = queue(&mut world, &deferred_room(), options(ProjectionMode::Play))?;
    deposit(&mut world, TrackWork::Cancel(whole))?;
    settle(&mut world, &service, AMPLE)?;
    assert_eq!(
        service.finished().len(),
        2,
        "the projection and the addition"
    );
    // The work cancelled is the whole projection, in play, before it began: never the
    // addition, in edit.
    let heard = service.heard.locked();
    let modes: Vec<_> = heard.cancelled.iter().map(|done| done.mode).collect();
    assert_eq!(modes, [ProjectionMode::Play]);
    assert!(heard.failed.is_empty());
    drop(heard);
    assert!(world.find_stable(id(0x11)).is_some());
    assert_eq!(world.status()?.reserved, 0);
    Ok(())
}

#[test]
fn a_part_added_goes_with_its_parent() -> Outcome {
    // The box, projected on demand under the floor, goes when the floor goes.
    let (mut world, service) = deferred_room_opened()?;
    deposit(
        &mut world,
        TrackWork::Add(Box::new(add_request(&[id(0x11)]))),
    )?;
    settle(&mut world, &service, AMPLE)?;
    let crate_box = world.find_stable(id(0x11)).ok_or("the box")?;
    let lid = world.find_stable(id(0x14)).ok_or("the lid")?;
    deposit(
        &mut world,
        TrackWork::Remove {
            document: KEY,
            objects: vec![id(0x10)],
        },
    )?;
    settle(&mut world, &service, AMPLE)?;
    assert!(!world.contains(crate_box));
    assert!(!world.contains(lid));
    assert_eq!(projected_len(&world, KEY), 1, "the lamp stays");
    assert_eq!(service.heard.locked().removed.last(), Some(&(KEY, 3)));
    Ok(())
}

#[test]
fn an_addition_of_nothing_is_refused() -> Outcome {
    let (mut world, service) = deferred_room_opened()?;
    deposit(&mut world, TrackWork::Add(Box::new(add_request(&[]))))?;
    settle(&mut world, &service, AMPLE)?;
    let codes: Vec<_> = service
        .heard
        .locked()
        .failed
        .iter()
        .map(|(_, error)| error.code())
        .collect();
    assert_eq!(codes, [t3dd_scene::project::codes::NOTHING_ASKED]);
    // The track is free: the next work runs.
    deposit(
        &mut world,
        TrackWork::Add(Box::new(add_request(&[id(0x11)]))),
    )?;
    settle(&mut world, &service, AMPLE)?;
    assert!(world.find_stable(id(0x11)).is_some());
    Ok(())
}

#[test]
fn unloading_an_absent_document_is_said() -> Outcome {
    let mut world = world()?;
    let service = Inline::new()?;
    deposit(&mut world, TrackWork::Unload(KEY))?;
    settle(&mut world, &service, AMPLE)?;
    let codes: Vec<_> = service
        .heard
        .locked()
        .failed
        .iter()
        .map(|(document, error)| (*document, error.code()))
        .collect();
    assert_eq!(codes, [(KEY, t3dd_scene::project::codes::WRONG_TRACK)]);
    Ok(())
}

#[test]
fn a_broken_source_in_play_is_refused_when_told_to_fail() -> Outcome {
    // The document reads; the document it includes has a value that does not: in play, with
    // `fail`, nothing is applied; with `continue`, the document loads.
    let source = "format = \"t3dd.scene.v1\"\nid = \"dddd000000000000-0000000000000009\"\n\n[[object]]\nid = \"dddd000000000000-0000000000000090\"\norder = \"a0\"\n\n[object.\"test.crate@1\"]\nlabel = \"source\"\nmass = \"heavy\"\n";
    let (world, failed, _) = load_on(1, (ROOM, &[source]), ProjectionMode::Play, OnError::Fail)?;
    assert!(matches!(
        failed.as_slice(),
        [Some(ProjectionError::LoadFailed { errors: 1 })]
    ));
    assert!(world.find_stable(id(0x10)).is_none(), "nothing applied");
    let (world, failed, _) = load_on(
        1,
        (ROOM, &[source]),
        ProjectionMode::Play,
        OnError::Continue,
    )?;
    assert!(failed.is_empty());
    assert!(world.find_stable(id(0x10)).is_some());
    Ok(())
}

#[test]
fn the_report_of_a_refusal_says_the_errors_of_the_sources() -> Outcome {
    // The document reads; its source has three values that do not: in play, with `fail`, the
    // refusal reports the three errors, each in the source.
    let source = "format = \"t3dd.scene.v1\"\nid = \"dddd000000000000-0000000000000009\"\n\n[[object]]\nid = \"dddd000000000000-0000000000000090\"\norder = \"a0\"\n\n[object.\"test.crate@1\"]\nlabel = \"one\"\nmass = \"heavy\"\n\n[[object]]\nid = \"dddd000000000000-0000000000000091\"\norder = \"a1\"\n\n[object.\"test.crate@1\"]\nlabel = \"two\"\nmass = \"heavy\"\n\n[[object]]\nid = \"dddd000000000000-0000000000000092\"\norder = \"a2\"\n\n[object.\"test.crate@1\"]\nlabel = \"three\"\nmass = \"heavy\"\n";
    let (_, failed, reports) = load_on(1, (ROOM, &[source]), ProjectionMode::Play, OnError::Fail)?;
    assert!(matches!(
        failed.as_slice(),
        [Some(ProjectionError::LoadFailed { errors: 3 })]
    ));
    let report = reports.first().ok_or("the report of the refusal")?;
    assert_eq!(report.errors, 3);
    let in_source = IssueDocument::Source {
        rank: 0,
        key: Some(DocumentKey(id(0x09))),
    };
    assert_eq!(report.detailed.len(), 3);
    assert!(
        report
            .detailed
            .iter()
            .all(|issue| issue.document == in_source)
    );
    Ok(())
}

#[test]
fn a_source_without_identity_is_named_by_its_rank() -> Outcome {
    // The second source has no identity and a value that does not read: what it met is
    // reported, named by its rank among the sources.
    let named = "format = \"t3dd.scene.v1\"\nid = \"dddd000000000000-0000000000000009\"\n";
    let nameless = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"dddd000000000000-0000000000000090\"\norder = \"a0\"\n\n[object.\"test.crate@1\"]\nlabel = \"one\"\nmass = \"heavy\"\n";
    let (_, failed, reports) = load_on(
        1,
        (ROOM, &[named, nameless]),
        ProjectionMode::Play,
        OnError::Fail,
    )?;
    assert_eq!(failed.len(), 1);
    let report = reports.first().ok_or("the report of the refusal")?;
    assert!(
        report
            .detailed
            .iter()
            .any(|issue| issue.document == IssueDocument::Source { rank: 1, key: None }),
        "{report:?}"
    );
    Ok(())
}

/// Whether the reading of `a_loading_cancelled_between_two_stages_says_it_ended` is held in its
/// migration, and whether the test let it go on.
static HELD: AtomicBool = AtomicBool::new(false);
static RELEASED: AtomicBool = AtomicBool::new(false);

/// A migration that holds the reading of its block until the test lets it go on: the
/// cancellation the test sends meanwhile comes between two stages of the same step.
fn hold_the_reading(_: &mut BlockValue<'_>) -> Result<(), MigrationError> {
    HELD.store(true, Ordering::Release);
    held_until(&RELEASED);
    Ok(())
}

static HOLD: &[MigrationStep] = &[MigrationStep {
    type_name: "test.crate",
    from: 0,
    to: 1,
    summary: "holds the reading until the test lets it go on",
    action: StepAction::Run(hold_the_reading),
    fixture: ("", ""),
}];

/// Waits until `done` holds, at most the bound of a wait of a test.
fn wait_until(mut done: impl FnMut() -> bool) -> bool {
    t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut done)
}

#[test]
fn a_loading_cancelled_between_two_stages_says_it_ended() -> Outcome {
    let scheduler = Scheduler::start(
        &SchedulerConfig::for_tests(1, 1),
        &CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)?,
    )?;
    // Raised as it falls, the test failed or not, before the scheduler: the reading goes on.
    let release = Lift::releasing(&RELEASED);
    let spawner = scheduler.job_spawner();
    let world = world()?;
    let kept = Kept::default();
    let mut migrations = MigrationRegistry::new();
    migrations.declare(HOLD)?;
    // The floor's block is of the version before: its migration holds the reading, the
    // other blocks still to read after it.
    let text = format!("{ROOM}{}", crates(400)).replacen("test.crate@1", "test.crate@0", 1);
    let request = LoadRequest {
        track: TRACK,
        text: SceneText::from(text),
        source_texts: Vec::new(),
        types: Arc::new(world.types().clone()),
        migrations: Arc::new(migrations),
        document_limits: DocumentLimits::default(),
        resolve_limits: ResolveLimits::default(),
        options: options(ProjectionMode::Play),
        on_error: OnError::Fail,
        max_reported_errors: SceneLoadSettings::MAX_REPORTED_ERRORS_DEFAULT,
        slices: None,
        not_hosted: Arc::new(ModulesNotHosted::new()),
        admission: None,
        partial: None,
    };
    let job = LoadJob::new(request, Box::new(kept.clone()));
    let handle = kept.spawn(&spawner, Box::new(job))?;
    assert!(
        wait_until(|| HELD.load(Ordering::Acquire)),
        "the reading held"
    );
    assert!(spawner.cancel_job(handle));
    drop(release);
    assert!(wait_until(|| !kept.running()), "its end said");
    assert!(
        matches!(kept.failed.locked().as_slice(), [None]),
        "{:?}",
        kept.failed.locked()
    );
    assert!(kept.back.locked().is_empty(), "nothing given to the track");
    drop(scheduler);
    Ok(())
}

#[test]
fn a_link_type_is_left_out_and_counted() -> Outcome {
    let mut world = world_of(&[&RENDER_TYPES, &LINK_TYPES])?;
    let service = Inline::new()?;
    let text = ROOM.replace(
        "[object.\"test.crate@1\"]\nlabel = \"floor\"",
        "[object.\"test.tie@1\"]\nstrength = 2.0\n\n[object.\"test.crate@1\"]\nlabel = \"floor\"",
    );
    project(&mut world, &text, options(ProjectionMode::Edit), &service)?;
    let finished = service.finished();
    let done = finished.first().ok_or("an end")?;
    assert_eq!(done.entities, 3, "the projection is not refused");
    assert_eq!(done.excluded, 1);
    Ok(())
}

// ---- the node of the service batch ----

#[test]
fn scene_node_follows_the_modules_and_precedes_the_trim() -> Outcome {
    let service: Arc<dyn SceneService> = Arc::new(Inline::new()?);
    let node: Arc<dyn ServiceNode> = Arc::new(SceneNode::new(
        service,
        Arc::new(t3dd_scene::project::PendingFlags::new()),
        Arc::new(AtomicBool::new(true)),
    ));
    let modules = t3dd_tasks::test_support::exclusive_task(|_, _| Ok(ExclusiveOutcome::Continue));
    // The node of the modules is placed after the scene's, at rank 0: the ranks order them.
    let template = ServiceTemplate::track().with_nodes(&[node]).with_node(
        ServicePlace::BeforeTrim(0),
        "module.service",
        t3dd_base::ModuleName("module"),
        modules,
    );
    let names: Vec<&str> = template
        .assemble()
        .nodes
        .iter()
        .map(|node| node.name)
        .collect();
    assert_eq!(
        names,
        [
            "frame.service.answers",
            "module.service",
            SCENE_NODE,
            "frame.service.trim",
            "frame.service.end"
        ]
    );
    Ok(())
}

// ---- at rest ----

#[test]
fn idle_projection_costs_nothing() -> Outcome {
    let mut world = world()?;
    let service = Inline::new()?;
    project(&mut world, ROOM, options(ProjectionMode::Edit), &service)?;
    let before = world.fingerprint(FingerprintForm::Layout)?;
    let mut work = 0_u32;
    for _ in 0..10_000 {
        work += apply_pending(TRACK, &mut world, AMPLE, &service)?.work();
    }
    assert_eq!(work, 0);
    assert!(!has_work(&world));
    assert_eq!(world.fingerprint(FingerprintForm::Layout)?, before);
    Ok(())
}

#[test]
fn idle_projection_allocates_nothing() -> Outcome {
    let mut world = world()?;
    let service = Inline::new()?;
    project(&mut world, ROOM, options(ProjectionMode::Edit), &service)?;
    // Warm: the first passage at rest.
    apply_pending(TRACK, &mut world, AMPLE, &service)?;
    let mut outcome = Ok(ApplyProgress::default());
    let counted = allocations_of!(|| {
        for _ in 0..1_000 {
            outcome = apply_pending(TRACK, &mut world, AMPLE, &service);
            let _ = has_work(&world);
        }
    });
    outcome?;
    assert_eq!(counted, 0);
    Ok(())
}

// ---- the reading and the loading ----

#[test]
fn reading_in_pieces_gives_the_same_document() -> Outcome {
    let world = world_of(&[])?;
    let migrations = MigrationRegistry::new();
    let text = SceneText::from(format!("{ROOM}{}", crates(5)));
    let (whole, _) = open_document(&text.text, world.types(), &migrations)?;
    let context = DocumentRead {
        types: world.types(),
        migrations: &migrations,
        limits: DocumentLimits::default(),
    };
    let mut blocks = Blocks::new();
    cut_scene_text(&text, &mut blocks);
    let mut pieces = Document::new();
    let mut reading = DocumentReading::new();
    let mut reader = RecordReader::new();
    let mut report = ReadReport::new();
    let format = pieces.begin_reading(
        (&text, &blocks),
        &mut reading,
        &context,
        (&mut reader, &mut report),
    )?;
    for block in blocks.objects.chunks(1) {
        pieces.read_blocks(
            (&text, block, format),
            &mut reading,
            &context,
            (&mut reader, &mut report),
        )?;
    }
    pieces.finish_reading(&mut reading, &context, &mut report)?;
    let mut writer = DocumentWriter::new();
    let (mut first, mut second) = (String::new(), String::new());
    writer.write_text(&whole, &mut first)?;
    writer.write_text(&pieces, &mut second)?;
    assert_eq!(first, second);
    assert_eq!(pieces.len(), 8);
    Ok(())
}

/// The ends of the jobs of a loading, kept for the thread of the test, which deposits them as
/// the boundary would.
#[derive(Clone, Default)]
struct Kept {
    back: Arc<Mutex<Vec<TrackWork>>>,
    failed: Arc<Mutex<Vec<Option<ProjectionError>>>>,
    /// The reports of the loadings refused.
    reports: Arc<Mutex<Vec<LoadReport>>>,
    /// The jobs started and not ended.
    running: Arc<AtomicU32>,
}

impl Kept {
    fn running(&self) -> bool {
        self.running.load(Ordering::Acquire) > 0
    }

    fn ended(&self) {
        self.running.fetch_sub(1, Ordering::AcqRel);
    }

    /// Starts `job`, whose end comes back here. A job the scheduler refuses is dropped, and
    /// its drop says its end: a host has nothing more to say.
    fn spawn(
        &self,
        spawner: &JobSpawner,
        job: Box<dyn SteppedJob>,
    ) -> Result<JobHandle, TaskError> {
        self.running.fetch_add(1, Ordering::AcqRel);
        spawner.spawn_job(job, TRAITS)
    }
}

impl WorkReturn for Kept {
    fn give(&mut self, _track: TrackId, work: TrackWork) {
        self.back.locked().push(work);
        self.ended();
    }

    fn failed(&mut self, _track: TrackId, refusal: Option<(ProjectionError, LoadReport)>) {
        let error = refusal.map(|(error, report)| {
            self.reports.locked().push(report);
            error
        });
        self.failed.locked().push(error);
        self.ended();
    }

    fn parked(&mut self, _track: TrackId) {
        self.ended();
    }
}

/// The host of a loading on a scheduler: the fillings are jobs in steps.
struct Scheduled {
    spawner: JobSpawner,
    kept: Kept,
    done: Mutex<Vec<ProjectionFinished>>,
}

/// Fixed (structure): what a job of the loading declares.
const TRAITS: JobTraits = JobTraits {
    priority: JobPriority::Normal,
    blocking: false,
    indivisible: false,
    preparation: false,
};

impl SceneService for Scheduled {
    fn fill(&self, track: TrackId, order: FillOrder) {
        let job = FillJob::new(track, order, Box::new(self.kept.clone()));
        let _ = self.kept.spawn(&self.spawner, Box::new(job));
    }

    fn finished(&self, _track: TrackId, finished: &ProjectionFinished, _report: &LoadReport) {
        self.done.locked().push(*finished);
    }

    fn prepare(&self, _track: TrackId, request: LoadRequest) {
        let job = LoadJob::new(request, Box::new(self.kept.clone()));
        let _ = self.kept.spawn(&self.spawner, Box::new(job));
    }

    fn cancelled(&self, _track: TrackId, _finished: &ProjectionFinished) {
        self.kept.failed.locked().push(None);
    }

    fn failed(&self, _track: TrackId, _document: DocumentKey, error: ProjectionError) {
        self.kept.failed.locked().push(Some(error));
    }

    fn removed(&self, _track: TrackId, _document: DocumentKey, _entities: u32) {}
}

/// A world once its loading ended, what failed — a refusal, or `None` for a cancellation —
/// and the reports of the refusals.
type Loaded = (World, Vec<Option<ProjectionError>>, Vec<LoadReport>);

/// Loads `text` into a new world on a scheduler of `workers` frame workers, in `mode`, with
/// `on_error`: the world once the loading ended, and what failed.
fn load_on(
    workers: u32,
    texts: (&str, &[&str]),
    mode: ProjectionMode,
    on_error: OnError,
) -> Outcome<Loaded> {
    load_admitted(workers, texts, (mode, on_error), None)
}

/// `load_on`, the loading admitted against `admission`.
fn load_admitted(
    workers: u32,
    (text, sources): (&str, &[&str]),
    (mode, on_error): (ProjectionMode, OnError),
    admission: Option<LoadAdmission>,
) -> Outcome<Loaded> {
    let scheduler = Scheduler::start(
        &SchedulerConfig::for_tests(workers, 1),
        &CpuTopology::given_one_level(8)?,
    )?;
    let mut world = world()?;
    let kept = Kept::default();
    let service = Scheduled {
        spawner: scheduler.job_spawner(),
        kept: kept.clone(),
        done: Mutex::new(Vec::new()),
    };
    let request = LoadRequest {
        track: TRACK,
        text: SceneText::from(text.to_owned()),
        source_texts: sources
            .iter()
            .map(|source| SceneText::from((*source).to_owned()))
            .collect(),
        types: Arc::new(world.types().clone()),
        migrations: Arc::new(MigrationRegistry::new()),
        document_limits: DocumentLimits::default(),
        resolve_limits: ResolveLimits::default(),
        options: options(mode),
        on_error,
        max_reported_errors: SceneLoadSettings::MAX_REPORTED_ERRORS_DEFAULT,
        slices: Some(DecodeSlices {
            // One slice per block: each object crosses from one document to the other.
            chunk_bytes: 1,
            ..DecodeSlices::from_settings(
                &SceneLoadSettings::default(),
                scheduler.job_spawner(),
                JobPriority::Normal,
            )
        }),
        not_hosted: Arc::new(ModulesNotHosted::new()),
        admission,
        partial: None,
    };
    kept.spawn(
        &service.spawner,
        Box::new(LoadJob::new(request, Box::new(kept.clone()))),
    )?;
    for _ in 0..PASSAGES_MOST {
        let back: Vec<TrackWork> = kept.back.locked().drain(..).collect();
        for work in back {
            deposit(&mut world, work)?;
        }
        if has_work(&world) {
            apply_pending(TRACK, &mut world, AMPLE, &service)?;
        }
        if !service.done.locked().is_empty() || !kept.failed.locked().is_empty() {
            let failed = kept.failed.locked().clone();
            let reports = kept.reports.locked().clone();
            drop(scheduler);
            return Ok((world, failed, reports));
        }
        std::thread::sleep(TEST_PAUSE);
    }
    Err("the loading never ended".into())
}

/// A delta of the cell of `ROOM`, written against `base`: a field of the box changed, its name
/// given to no object that is not there, the lamp removed, a plank added under the box.
fn room_delta(base: CellFingerprint) -> String {
    let mut hex = [0_u8; CONTENT_HASH_TEXT_BYTES];
    base.0.write_text(&mut hex);
    format!(
        r#"format = "t3dd.cell_delta.v1"
cell = "L3:12,-4,0"
base = "{}"

[[override]]
target = "dddd000000000000-0000000000000011"
component = "test.crate@1"
field = "mass"
value = 7.5

[[override]]
target = "dddd000000000000-0000000000000099"
component = "test.crate@1"
field = "mass"
value = 1.0

[[removed]]
target = "dddd000000000000-0000000000000012"

[[object]]
id = "dddd000000000000-0000000000000050"
name = "Plank"
parent = "dddd000000000000-0000000000000011"
order = "a0"

[object."test.crate@1"]
label = "plank"
mass = 0.25
target = "dddd000000000000-0000000000000010"
"#,
        core::str::from_utf8(&hex).unwrap_or_default()
    )
}

/// A cell projected twice, by one thread or by several at once, gives the same bytes and the
/// same version; its batch applied makes the cell with its delta; a delta written against
/// another content is left aside whole.
#[test]
fn cell_projection_is_pure() -> Outcome {
    let mut world = world()?;
    let types = world.types().clone();
    let migrations = MigrationRegistry::new();
    let (cell, _) = open_document(&(ROOM.to_owned() + &crates(300)), &types, &migrations)?;
    let source = CellSource {
        document: &cell,
        fingerprint: CellFingerprint(ContentHash::of(b"the cooked cell")),
    };
    let context = CellContext {
        types: &types,
        migrations: &migrations,
        limits: ResolveLimits::default(),
    };
    let read = |base: &[u8]| {
        CellDelta::read(
            &room_delta(CellFingerprint(ContentHash::of(base))),
            &DocumentRead {
                types: &types,
                migrations: &migrations,
                limits: DocumentLimits::default(),
            },
            &mut RecordReader::new(),
            &mut ReadReport::new(),
        )
    };
    let delta = read(b"the cooked cell")?;
    let mut first = project_cell(source, Some(&delta), context)?;
    let bytes = first.batch.fingerprint()?;
    // Made again by this thread, then by several at once.
    for threads in [1, 4] {
        std::thread::scope(|scope| -> Outcome {
            let works: Vec<_> = (0..threads)
                .map(|_| {
                    scope.spawn(|| {
                        let again = project_cell(source, Some(&delta), context)?;
                        Ok::<_, ProjectionError>((again.batch.fingerprint()?, again.version))
                    })
                })
                .collect();
            for work in works {
                let again = work.join().map_err(|_| "a thread of the test")?;
                assert_eq!(again?, (bytes, first.version));
            }
            Ok(())
        })?;
    }
    assert_eq!(first.delta, Some(CellBase::Matches));
    assert_eq!(
        first.delta_left, 1,
        "the change of an object that is not there"
    );
    // The box named the lamp, removed.
    assert_eq!(first.dangling, 1);

    // Another content of the cell: the delta is left aside, the cell comes as it is cooked.
    let cooked = project_cell(source, None, context)?;
    assert_ne!(cooked.batch.fingerprint()?, bytes);
    assert_ne!(cooked.version, first.version);
    let stale = read(b"the cell before")?;
    let aside = project_cell(source, Some(&stale), context)?;
    assert_eq!(aside.delta, Some(CellBase::Changed));
    assert_eq!(aside.batch.fingerprint()?, cooked.batch.fingerprint()?);
    assert_eq!(aside.version, cooked.version);

    // The batch applied, by counts as every batch of a cell.
    let origin = BatchOrigin::Cell {
        cell: CellKey::new(3, 12, -4, 0)?,
        version: first.version,
    };
    for _ in 0..PASSAGES_MOST {
        if world.apply_creation_batch(&mut first.batch, origin)?.done() {
            break;
        }
    }
    let found = |of: u64| world.find_stable(id(of));
    let crate_box = found(0x11).ok_or("the box")?;
    let plank = found(0x50).ok_or("the plank")?;
    assert_eq!(
        crate_of(&world, crate_box)?.mass.to_bits(),
        7.5_f32.to_bits()
    );
    assert_eq!(
        crate_of(&world, plank)?.target,
        found(0x10).map(EntityHandle::raw)
    );
    assert_eq!(found(0x12), None, "the lamp is removed");
    assert_eq!(world.status()?.entities, 303);
    let parent = world.types().key_of::<ParentLink>().ok_or("the parents")?;
    let link = world.read_reflected(plank, parent)?;
    assert_eq!(
        value_as::<ParentLink>(&*link).map(|link| link.parent),
        Some(crate_box)
    );
    Ok(())
}

/// A filling whose step panics (the code of a component of the game in fault) still says its end:
/// the node gives back the handles it reserved and says the failure, never waiting for ever.
#[test]
fn a_filling_that_panics_says_it_ended() -> Outcome {
    let scheduler = Scheduler::start(
        &SchedulerConfig::for_tests(1, 1),
        &CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)?,
    )?;
    let kept = Kept::default();
    let service = Scheduled {
        spawner: scheduler.job_spawner(),
        kept: kept.clone(),
        done: Mutex::new(Vec::new()),
    };
    let mut world = world_of(&[&FRAGILE_TYPES])?;
    let text = "format = \"t3dd.scene.v1\"\nid = \"dddd000000000000-0000000000000001\"\n\n[[object]]\nid = \"dddd000000000000-0000000000000010\"\n\n[object.\"test.fragile@1\"]\nlevel = 2\n";
    queue(&mut world, text, options(ProjectionMode::Edit))?;
    FRAGILE_BREAKS.store(true, Ordering::Release);
    apply_pending(TRACK, &mut world, AMPLE, &service)?;
    assert_eq!(world.status()?.reserved, 1);
    assert!(
        t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || !kept.running()),
        "the filling never said its end"
    );
    for work in kept.back.locked().drain(..) {
        deposit(&mut world, work)?;
    }
    apply_pending(TRACK, &mut world, AMPLE, &service)?;
    assert!(matches!(
        kept.failed.locked().as_slice(),
        [Some(ProjectionError::Unfilled)]
    ));
    assert_eq!(world.status()?.reserved, 0);
    assert!(!has_work(&world));
    Ok(())
}

/// Each passage of the node that did something keeps one record: the last step the track played
/// before it, and what it did. A passage that did nothing keeps none.
#[test]
fn each_slice_is_recorded_with_its_step() -> Outcome {
    let mut registry = TypeRegistry::new();
    registry.declare(&SPATIAL_TYPES);
    registry.declare(&TEST_TYPES);
    registry.declare_resources(&SPATIAL_RESOURCES);
    registry.declare_resources(&SCENE_RESOURCES);
    registry.declare_resources(&STEP_RESOURCES);
    let mut world = tight(World::new(&registry.freeze()?, &test_rules())?)?;
    install(&mut world)?;
    world.insert_resource(SimClock::default())?;
    let slices = record_slices(
        &mut world,
        NonZeroUsize::new(PASSAGES_MOST).ok_or("a room")?,
    )?;

    let service = Inline::new()?;
    let mut small = options(ProjectionMode::Edit);
    small.reserve_chunk = *SceneLoadSettings::RESERVE_CHUNK_RANGE.start();
    queue(&mut world, &many(100), small)?;
    let mut expected = Vec::new();
    for step in 1..u64::try_from(PASSAGES_MOST)? {
        world.resource_mut::<SimClock>()?.tick = TickIndex(step);
        for work in service.take_back() {
            deposit(&mut world, work)?;
        }
        if !has_work(&world) {
            break;
        }
        let done = apply_pending(TRACK, &mut world, NONE, &service)?;
        if done.work() > 0 {
            expected.push(SliceRecord {
                tick: TickIndex(step),
                reserved: done.reserved,
                groups: done.groups,
                destroyed: done.destroyed,
                finished: done.finished,
            });
        }
    }
    // At rest: nothing more is written.
    apply_pending(TRACK, &mut world, NONE, &service)?;
    let mut kept = Vec::new();
    let read = slices.read_after(0, |_, record| kept.push(record));
    assert_eq!(read.missed, 0);
    assert_eq!(kept, expected);
    let sums = kept.iter().fold((0, 0, 0), |sums, record| {
        (
            sums.0 + record.reserved,
            sums.1 + record.groups,
            sums.2 + record.finished,
        )
    });
    assert_eq!(sums, (100, 100, 1));
    Ok(())
}

/// The filling begins with the first slice of handles and follows the reservation one slice
/// behind: it never waits for all of them, and the world is the one a single slice gives. An
/// object that names one further on waits for its slice.
#[test]
fn the_filling_follows_the_reservation_one_slice_behind() -> Outcome {
    let by_slices = |chunk: u32, text: &str| -> Outcome<(World, Vec<u32>)> {
        let mut options = options(ProjectionMode::Play);
        options.reserve_chunk = chunk;
        let mut world = world()?;
        let service = Inline::new()?;
        queue(&mut world, text, options)?;
        let mut fills = Vec::new();
        for _ in 0..PASSAGES_MOST {
            for work in service.take_back() {
                deposit(&mut world, work)?;
            }
            if !has_work(&world) {
                break;
            }
            if apply_pending(TRACK, &mut world, NONE, &service)?.reserved > 0 {
                fills.push(service.fills.load(Ordering::Acquire));
            }
        }
        assert_eq!(service.finished().len(), 1);
        assert_eq!(world.status()?.reserved, 0);
        Ok((world, fills))
    };
    let text = many(200);
    let (whole, fills) = by_slices(1_024, &text)?;
    assert_eq!(fills, [1]);
    let (sliced, fills) = by_slices(64, &text)?;
    assert_eq!(fills, [1, 2, 3, 4], "started again with each slice");
    assert_eq!(
        whole.fingerprint(FingerprintForm::Content)?,
        sliced.fingerprint(FingerprintForm::Content)?
    );
    // The first object names the last, by the order of the siblings (`a99`): the filling starts
    // again once, with the last slice.
    let last = format!("dddd000000000000-{:016x}", 0x1000 + 99);
    let named = text.replacen(
        "mass = 0.0\n",
        &format!("mass = 0.0\ntarget = \"{last}\"\n"),
        1,
    );
    let (world, fills) = by_slices(64, &named)?;
    assert_eq!(fills, [1, 1, 1, 2]);
    let first = world.find_stable(id(0x1000)).ok_or("the first")?;
    assert_eq!(
        crate_of(&world, first)?.target,
        world.find_stable(id(0x1000 + 99)).map(EntityHandle::raw)
    );
    Ok(())
}

#[test]
fn load_same_document_1_and_n_workers() -> Outcome {
    let text = format!("{ROOM}{}", crates(400));
    let (one, failed, _) = load_on(1, (&text, &[]), ProjectionMode::Play, OnError::Fail)?;
    assert!(failed.is_empty());
    let (several, failed, _) = load_on(4, (&text, &[]), ProjectionMode::Play, OnError::Fail)?;
    assert!(failed.is_empty());
    assert_eq!(
        one.fingerprint(FingerprintForm::Content)?,
        several.fingerprint(FingerprintForm::Content)?
    );
    assert_eq!(
        one.fingerprint(FingerprintForm::Layout)?,
        several.fingerprint(FingerprintForm::Layout)?
    );
    assert_eq!(
        one.find_stable(id(0x11))
            .map(|entity| crate_of(&one, entity).map(|value| value.label).ok()),
        Some(Some(String::from("box")))
    );
    Ok(())
}

#[test]
fn a_loading_whose_peak_does_not_hold_is_refused_before_anything_is_read() -> Outcome {
    // The memory left holds the reading of the text, not the copies of its values: refused at
    // once, nothing applied; with room, the same loading goes.
    let text = format!("{ROOM}{}", crates(400));
    let settings = SceneLoadSettings::default();
    let bytes = u64::try_from(text.len())?;
    let peak = estimate_peak(bytes, &settings);
    let tight = LoadAdmission {
        memory_left: bytes,
        settings: settings.clone(),
    };
    let (world, failed, _) = load_admitted(
        1,
        (&text, &[]),
        (ProjectionMode::Play, OnError::Fail),
        Some(tight),
    )?;
    assert!(matches!(
        failed.as_slice(),
        [Some(ProjectionError::MemoryInsufficient { estimate, .. })] if *estimate == peak
    ));
    assert_eq!(
        failed
            .first()
            .and_then(|error| error.map(|error| error.code())),
        Some(t3dd_scene::project::codes::MEMORY_INSUFFICIENT)
    );
    assert_eq!(world.status()?.entities, 0, "nothing applied");
    let ample = LoadAdmission {
        memory_left: peak.saturating_mul(4),
        settings,
    };
    let (world, failed, _) = load_admitted(
        1,
        (&text, &[]),
        (ProjectionMode::Play, OnError::Fail),
        Some(ample),
    )?;
    assert!(failed.is_empty());
    assert!(world.find_stable(id(0x10)).is_some());
    Ok(())
}

#[test]
fn a_loading_in_play_stops_on_an_error_unless_told_to_go_on() -> Outcome {
    let broken = ROOM.replace("mass = 2.5", "mass = \"heavy\"");
    let (world, failed, _) = load_on(1, (&broken, &[]), ProjectionMode::Play, OnError::Fail)?;
    assert!(matches!(
        failed.as_slice(),
        [Some(ProjectionError::LoadFailed { errors: 1 })]
    ));
    assert!(
        failed
            .first()
            .and_then(|error| error.map(|error| error.code()))
            == Some(t3dd_scene::project::codes::LOAD_FAILED)
    );
    assert!(world.find_stable(id(0x10)).is_none(), "nothing applied");
    // Told to go on, what reads is loaded; in edit, a damaged document always opens.
    for (mode, on_error) in [
        (ProjectionMode::Play, OnError::Continue),
        (ProjectionMode::Edit, OnError::Fail),
    ] {
        let (world, failed, _) = load_on(1, (&broken, &[]), mode, on_error)?;
        assert!(failed.is_empty());
        assert!(world.find_stable(id(0x10)).is_some());
    }
    Ok(())
}
