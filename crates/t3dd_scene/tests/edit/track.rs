//! An edit called through its command at the boundary of the edit track of its document
//! (docs/design/scene.md §3.15): the step recorded and said in the envelope, the world of the
//! track following the edit, and the undos and redos once the next edit projects; a document
//! that is not edited in the track is refused.

use core::any::{Any, TypeId};
use core::num::NonZeroU32;
use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::Outcome;
use t3dd_base::{HostSet, KnownModule, ModuleName, RawHandle, StableId, TickIndex, TrackId};
use t3dd_command::test_support::{local_person, test_registry_after};
use t3dd_command::{
    BoundaryBudget, BoundaryInput, BoundaryReads, CallRequest, CallSource, CallTicket, DocumentId,
    Envelope, HistoryBounds, HistoryStore, OpenDocuments, PlayLimits, PlayerTable, Registry,
    Status, TrackCommands, WorldAccess, WorldRead, apply_surface_writes,
};
use t3dd_ecs::spatial::{SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_ecs::test_support::test_rules;
use t3dd_ecs::{FrozenTypes, TypeRegistry, World};
use t3dd_reflect::value_as;
use t3dd_scene::compose::{Resolution, ResolveContext, ResolveLimits, Resolver};
use t3dd_scene::document::DocumentKey;
use t3dd_scene::edit::EditedDocument;
use t3dd_scene::load::LoadReport;
use t3dd_scene::migrate::MigrationRegistry;
use t3dd_scene::project::{
    BatchFill, FillInputs, FillOrder, FilledProjection, PlanOptions, PreparedProjection,
    ProjectionError, ProjectionFinished, ProjectionMode, ProjectionOptions, ProjectionPlan,
    ProjectionSources, SCENE_RESOURCES, SceneService, TrackWork, apply_pending, deposit, has_work,
    install,
};
use t3dd_scene::settings::{SceneEditSettings, SceneLoadSettingSets};

use super::documents::open_document;
use super::{CRATE, CRATE_2, Crate, EDIT_TYPES, ROOM};

/// The arguments of the edit of the tests: a crate, the document it lies in, its mass.
#[t3dd_command::command_args]
#[reflect(name = "test.weigh_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WeighArgs {
    /// The rank of the document's handle.
    #[reflect(range(1..=8))]
    pub document: u32,
    /// The second crate rather than the first.
    pub second: bool,
    /// The mass.
    #[reflect(range(0.0..=1000.0))]
    pub mass: f32,
}

/// The handle of the document of rank `rank`.
fn document_id(rank: u32) -> DocumentId {
    DocumentId::from_raw(RawHandle::new(rank, NonZeroU32::MIN))
}

/// The command of the tests: weighs a crate of the room, through its edit track.
#[t3dd_command::command_set(module = "test")]
mod weighing {
    use t3dd_command::{CommandError, EditCtx, NoResult, ObserveCtx, Plan};
    use t3dd_scene::edit::{Edit, EditError, edit_in_track};

    use super::{CRATE, CRATE_2, Crate, WeighArgs, document_id};

    /// Set the mass of a crate.
    #[command(name = "test.crate.mass.set", effect = edit, undo = step,
              example(args = r#"{"document": 1, "second": false, "mass": 3.0}"#))]
    fn weigh(args: &WeighArgs, ctx: &mut EditCtx<'_>) -> Result<NoResult, CommandError> {
        let object = if args.second { CRATE_2 } else { CRATE };
        let missing = || EditError::ComponentNotFound(object).to_command();
        let component = ctx
            .world()
            .as_any_mut()
            .downcast_mut::<t3dd_ecs::World>()
            .and_then(|world| world.types().key_of::<Crate>())
            .ok_or_else(missing)?;
        let mut field = t3dd_base::FieldPath::EMPTY;
        field.push(super::super::MASS).map_err(|_| missing())?;
        let edit = Edit::SetField {
            object,
            component,
            field,
            value: &args.mass,
        };
        edit_in_track(
            ctx,
            document_id(args.document),
            &edit,
            "test.crate.mass.set",
        )?;
        Ok(NoResult::default())
    }

    /// What `test.crate.mass.set` would change.
    #[plan]
    fn weigh_plan(_args: &WeighArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

/// The modules of the tests.
static DIRECTORY: &[KnownModule] = &[KnownModule {
    name: ModuleName("test"),
    extra_domains: &[],
    hosts: HostSet::ALL,
}];

/// The world of the edit track: its entities, the documents edited there, and the tables the
/// boundary of the commands keeps.
struct Track {
    world: World,
    documents: OpenDocuments,
    reads: BoundaryReads,
    players: PlayerTable,
}

impl WorldRead for Track {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        let resource: &dyn Any = if id == TypeId::of::<OpenDocuments>() {
            &self.documents
        } else if id == TypeId::of::<BoundaryReads>() {
            &self.reads
        } else if id == TypeId::of::<PlayerTable>() {
            &self.players
        } else {
            return WorldRead::with_resource(&self.world, id, f);
        };
        f(resource);
        true
    }

    fn as_any(&self) -> &dyn Any {
        WorldRead::as_any(&self.world)
    }
}

impl WorldAccess for Track {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        let resource: &mut dyn Any = if id == TypeId::of::<OpenDocuments>() {
            &mut self.documents
        } else if id == TypeId::of::<BoundaryReads>() {
            &mut self.reads
        } else if id == TypeId::of::<PlayerTable>() {
            &mut self.players
        } else {
            return WorldAccess::with_resource_mut(&mut self.world, id, f);
        };
        f(resource);
        true
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        WorldAccess::as_any_mut(&mut self.world)
    }
}

/// The host of the projection of the tests: a batch filled at once, its end kept for the
/// next passage of the node.
#[derive(Default)]
struct Filler(Mutex<Vec<TrackWork>>);

impl SceneService for Filler {
    fn fill(&self, _track: TrackId, order: FillOrder) {
        let FillOrder { prepared, handles } = order;
        let mut fill = BatchFill::new();
        let filled = fill
            .begin(&prepared.plan, &prepared.types, &handles)
            .and_then(|mut batch| {
                let inputs = FillInputs {
                    plan: &prepared.plan,
                    handles: &handles,
                    resolution: &prepared.resolution,
                    sources: &*prepared.sources,
                    projected: None,
                };
                fill.fill(&inputs, &mut batch, &mut || false).map(|_| batch)
            });
        let made = prepared.plan.map_of(&handles);
        let work = match filled {
            Ok(batch) => TrackWork::Filled(Box::new(FilledProjection {
                prepared,
                handles,
                batch,
                dangling: fill.dangling(),
                made,
            })),
            Err(_) => TrackWork::FillFailed {
                document: prepared.document,
                slice: prepared.options.reserve_chunk,
                handles,
            },
        };
        self.0.locked().push(work);
    }

    fn prepare(&self, _track: TrackId, _request: t3dd_scene::load::LoadRequest) {}

    fn finished(&self, _track: TrackId, _finished: &ProjectionFinished, _report: &LoadReport) {}

    fn cancelled(&self, _track: TrackId, _finished: &ProjectionFinished) {}

    fn failed(&self, _track: TrackId, _document: DocumentKey, _error: ProjectionError) {}

    fn removed(&self, _track: TrackId, _document: DocumentKey, _entities: u32) {}
}

/// Fixed (structure): the most passages of the node a projection of the tests takes.
const PASSAGES_MOST: usize = 64;

/// Budget enough for any passage of these tests.
const AMPLE: t3dd_base::NanoDuration = t3dd_base::NanoDuration(10_000_000_000);

/// The types of the world of the tests: the spatial ones, the edited ones, the scene's state.
fn world_types() -> Outcome<FrozenTypes> {
    let mut registry = TypeRegistry::new();
    registry.declare(&SPATIAL_TYPES);
    registry.declare(&EDIT_TYPES);
    registry.declare_resources(&SPATIAL_RESOURCES);
    registry.declare_resources(&SCENE_RESOURCES);
    Ok(registry.freeze()?)
}

/// `ROOM` projected for edition into a world of `types`.
fn projected_room(types: &FrozenTypes) -> Outcome<World> {
    let mut world = World::new(types, &test_rules())?;
    install(&mut world)?;
    let migrations = MigrationRegistry::new();
    let (document, _) = open_document(ROOM, types, &migrations)?;
    let key = document.key().ok_or("a document with an identity")?;
    let sources = ProjectionSources::new(document);
    let mut resolution = Resolution::new();
    Resolver::new().resolve(
        key,
        &ResolveContext {
            sources: &sources,
            types,
            migrations: &migrations,
            limits: ResolveLimits::default(),
            expanded: &[],
        },
        &mut resolution,
    )?;
    let options = ProjectionOptions::from_settings(
        &SceneLoadSettingSets::default(),
        ProjectionMode::Edit,
        (false, false),
    );
    let mut plan = ProjectionPlan::new();
    plan.prepare(
        &resolution,
        &sources,
        types,
        PlanOptions {
            identities: options.identities,
            roots: None,
            projected: None,
        },
    )?;
    deposit(
        &mut world,
        TrackWork::Prepared(Box::new(PreparedProjection {
            document: key,
            sources: Arc::new(sources),
            resolution,
            plan,
            types: Arc::new(types.clone()),
            options,
            roots: Vec::new(),
            projected: None,
            revision: None,
            report: LoadReport::default(),
        })),
    )?;
    let filler = Filler::default();
    for _ in 0..PASSAGES_MOST {
        let back: Vec<TrackWork> = filler.0.locked().drain(..).collect();
        for work in back {
            deposit(&mut world, work)?;
        }
        if !has_work(&world) {
            return Ok(world);
        }
        apply_pending(TrackId::MAIN, &mut world, AMPLE, &filler)?;
    }
    Err("the projection never settled".into())
}

/// The edit track of the tests: the room projected and open for edition under the handle of
/// rank 1, the commands of the tests, a person calling them.
struct Bench {
    registry: Registry,
    track: Track,
    commands: TrackCommands,
    history: HistoryStore,
    limits: PlayLimits,
    source: CallSource,
    tick: u64,
}

impl Bench {
    fn open() -> Outcome<Self> {
        let registry =
            test_registry_after(DIRECTORY, &[&t3dd_command::CORE_SET, &weighing::SET], None)?;
        let rate = NonZeroU32::new(registry.host().steps_per_second).ok_or("a rate")?;
        let limits = PlayLimits::with_rules(rate);
        let commands = registry
            .open_track(TrackId::MAIN, &limits)
            .map_err(|error| format!("the track opens: {error:?}"))?;
        let mut players =
            PlayerTable::new(&limits).map_err(|error| format!("the players: {error:?}"))?;
        players.add(true).ok_or("a local player")?;
        let types = world_types()?;
        let world = projected_room(&types)?;
        let (document, _) = open_document(ROOM, &types, &MigrationRegistry::new())?;
        let mut documents = OpenDocuments::default();
        documents.open(
            document_id(1),
            Box::new(EditedDocument::new(
                document,
                Arc::new(types),
                &SceneEditSettings::default(),
            )),
        );
        Ok(Self {
            track: Track {
                world,
                documents,
                reads: BoundaryReads::new(&commands),
                players,
            },
            commands,
            history: HistoryStore::new(HistoryBounds {
                max_steps: 1_000,
                max_bytes: 64 << 20,
            }),
            limits,
            source: local_person(false),
            registry,
            tick: 0,
        })
    }

    /// Calls `name` with `args`, then one boundary of the track: its answer.
    fn call(&mut self, name: &str, args: &str) -> Outcome<Box<Envelope>> {
        let invocation = match self
            .registry
            .call(&mut self.source, CallRequest::json(name, args))
        {
            CallTicket::Ready(envelope) => return Ok(envelope),
            CallTicket::Queued(invocation) => invocation,
        };
        let step_ns = 1_000_000_000 / u64::from(self.registry.host().steps_per_second.max(1));
        apply_surface_writes(
            &self.registry,
            BoundaryInput {
                world: &mut self.track,
                steps: &mut self.history,
                tick: TickIndex(self.tick),
                opens_step: true,
                track: TrackId::MAIN,
                budget: BoundaryBudget::with_defaults(step_ns),
                play_limits: self.limits,
                commands: &mut self.commands,
                hook: None,
            },
        );
        self.tick += 1;
        while let Some(envelope) = self.registry.take_outbound() {
            if envelope.invocation == invocation {
                return Ok(envelope);
            }
        }
        Err(format!("{name} answered").into())
    }

    /// The mass of `object` in the world.
    fn world_mass(&self, object: StableId) -> Outcome<f32> {
        let world = &self.track.world;
        let entity = world.find_stable(object).ok_or("the entity of the crate")?;
        let key = world.types().key_of::<Crate>().ok_or("a crate")?;
        let value = world.read_reflected(entity, key)?;
        Ok(value_as::<Crate>(&*value).ok_or("a crate")?.mass)
    }
}

#[test]
fn an_edit_through_its_track_reaches_the_world() -> Outcome {
    let mut bench = Bench::open()?;
    assert_eq!(bench.world_mass(CRATE)?, 2.0);
    let weighed = bench.call(
        "test.crate.mass.set",
        r#"{"document": 1, "second": false, "mass": 7.5}"#,
    )?;
    assert_eq!(weighed.status, Status::Done, "{:?}", weighed.error);
    assert!(weighed.undo.is_some(), "the envelope names its step");
    assert_eq!(bench.world_mass(CRATE)?, 7.5);
    // The undo changes the document; the world follows at the next edit of the track.
    let undone = bench.call("history.undo", r#"{"document": "1v1"}"#)?;
    assert_eq!(undone.status, Status::Done, "{:?}", undone.error);
    let other = bench.call(
        "test.crate.mass.set",
        r#"{"document": 1, "second": true, "mass": 1.25}"#,
    )?;
    assert_eq!(other.status, Status::Done, "{:?}", other.error);
    assert_eq!(bench.world_mass(CRATE)?, 2.0);
    assert_eq!(bench.world_mass(CRATE_2)?, 1.25);
    Ok(())
}

#[test]
fn an_edit_of_a_document_edited_elsewhere_is_refused() -> Outcome {
    let mut bench = Bench::open()?;
    let refused = bench.call(
        "test.crate.mass.set",
        r#"{"document": 2, "second": false, "mass": 7.5}"#,
    )?;
    let error = refused.error.ok_or("a refusal")?;
    assert_eq!(error.0.code.as_str(), "scene.wrong_track");
    assert_eq!(bench.world_mass(CRATE)?, 2.0);
    Ok(())
}
