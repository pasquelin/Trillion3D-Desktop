//! An edit called through its command at the boundary of the edit track of its document
//! (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/006-editions-annulation-et-reglages-de-scene.md §3.15): the step recorded and said in the envelope, the world of the
//! track following the edit, and the undos and redos once the next edit projects; a document
//! that is not edited in the track is refused.

use core::any::{Any, TypeId};
use core::cell::Cell;
use core::num::NonZeroU32;
use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::Outcome;
use t3dd_base::{HostSet, KnownModule, ModuleName, RawHandle, StableId, TickIndex, TrackId};
use t3dd_command::test_support::{local_person, test_registry_after};
use t3dd_command::{
    Author, AuthorId, AuthorKind, BoundaryBudget, BoundaryInput, BoundaryReads, CallRequest,
    CallSource, CallTicket, ChangeKey, CommandError, DocumentAccess, DocumentId, Envelope,
    HistoryStore, InvocationId, OpenDocuments, PlayLimits, PlayerTable, Registry, Status,
    StepGroup, StepScope, StepSink, TrackCommands, UndoCall, UndoCtx, UndoEntry, UndoProgress,
    UndoRequest, WorldAccess, WorldRead, apply_surface_writes,
};
use t3dd_ecs::spatial::{SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_ecs::test_support::test_rules;
use t3dd_ecs::{FrozenTypes, TypeRegistry, World};
use t3dd_reflect::value_as;
use t3dd_scene::document::DocumentKey;
use t3dd_scene::edit::EditedDocument;
use t3dd_scene::load::LoadReport;
use t3dd_scene::migrate::MigrationRegistry;
use t3dd_scene::project::{
    BatchFill, FillInputs, FillOrder, FilledProjection, ProjectionError, ProjectionFinished,
    ProjectionMode, ProjectionOptions, SCENE_RESOURCES, SceneService, TrackWork, apply_pending,
    deposit, follow_edit_settings, has_work, install,
};
use t3dd_scene::settings::{SceneEditSettings, SceneLoadSettingSets};

use super::prepared::prepared;
use super::{CRATE, CRATE_2, Crate, EDIT_TYPES, Placement, ROOM};
use t3dd_scene::test_support::open_document;

thread_local! {
    /// The allocations of the last `edit_in_track` the command of the tests made on this
    /// thread, the one of the boundary the test runs.
    static EDIT_ALLOCATIONS: Cell<Option<u64>> = const { Cell::new(None) };
}

/// The arguments of the edit of the tests: a crate, the document it lies in, its mass.
#[t3dd_command::command_args]
#[reflect(name = "test.weigh_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WeighArgs {
    /// The handle of the document, as text (`1v1`): what an explicit gesture on a document
    /// reads.
    pub document: String,
    /// The second crate rather than the first.
    pub second: bool,
    /// The position of the crate along its first axis rather than its mass: a field of a
    /// component without a text or a list, what a drag in the viewport writes.
    pub along: bool,
    /// The label of the crate rather than its mass, when not empty: a field that holds a text.
    pub label: String,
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
    use t3dd_base::test_support::allocations_of;
    use t3dd_command::{CommandError, DocumentId, EditCtx, NoResult, ObserveCtx, Plan};
    use t3dd_scene::edit::{Edit, EditError, edit_in_track};

    use super::{CRATE, CRATE_2, Crate, EDIT_ALLOCATIONS, Placement, WeighArgs};

    /// Set the mass of a crate.
    #[command(name = "test.crate.mass.set", effect = edit, undo = step,
              takes_several_boundaries = false,
              example(args = r#"{"document": "1v1", "second": false, "along": false, "label": "", "mass": 3.0}"#))]
    fn weigh(args: &WeighArgs, ctx: &mut EditCtx<'_>) -> Result<NoResult, CommandError> {
        let object = if args.second { CRATE_2 } else { CRATE };
        let missing = || EditError::ComponentNotFound(object).to_command();
        let component = ctx
            .world()
            .as_any_mut()
            .downcast_mut::<t3dd_ecs::World>()
            .and_then(|world| {
                if args.along {
                    world.types().key_of::<Placement>()
                } else {
                    world.types().key_of::<Crate>()
                }
            })
            .ok_or_else(missing)?;
        let mut field = t3dd_base::FieldPath::EMPTY;
        let named = !args.label.is_empty();
        let rank = if args.along {
            super::super::POSITION
        } else if named {
            super::super::LABEL
        } else {
            super::super::MASS
        };
        field.push(rank).map_err(|_| missing())?;
        let position = [f64::from(args.mass), 0.0, 0.0];
        let edit = Edit::SetField {
            object,
            component,
            field,
            value: if args.along {
                &position
            } else if named {
                &args.label
            } else {
                &args.mass
            },
        };
        let document =
            DocumentId::parse(&args.document).map_err(|_| EditError::WrongTrack.to_command())?;
        let mut done = Ok(());
        let counted = allocations_of!(|| {
            done = edit_in_track(ctx, document, &edit, "test.crate.mass.set").map(|_| ());
        });
        EDIT_ALLOCATIONS.with(|cell| cell.set(Some(counted)));
        done?;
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
    /// How many times the documents were reached to be changed.
    documents_reached: usize,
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
            self.documents_reached += 1;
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
    let options = ProjectionOptions::from_settings(
        &SceneLoadSettingSets::default(),
        ProjectionMode::Edit,
        (false, false),
    );
    let room = prepared(ROOM, &world, options)?;
    deposit(&mut world, TrackWork::Prepared(room))?;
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
                documents_reached: 0,
            },
            commands,
            history: HistoryStore::new(super::BOUNDS),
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
                owner_state: None,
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

    /// What `read` takes from the component `T` of `object` in the world.
    fn world_read<T: t3dd_ecs::Component, R>(
        &self,
        object: StableId,
        read: impl FnOnce(&T) -> R,
    ) -> Outcome<R> {
        let world = &self.track.world;
        let entity = world.find_stable(object).ok_or("the entity of the crate")?;
        let key = world.types().key_of::<T>().ok_or("the type")?;
        let value = world.read_reflected(entity, key)?;
        Ok(read(value_as::<T>(&*value).ok_or("a value of the type")?))
    }

    /// The position of `object` in the world.
    fn world_position(&self, object: StableId) -> Outcome<[f64; 3]> {
        self.world_read(object, |placement: &Placement| placement.position)
    }

    /// The label of `object` in the world.
    fn world_label(&self, object: StableId) -> Outcome<String> {
        self.world_read(object, |held: &Crate| held.label.clone())
    }

    /// The mass of `object` in the world.
    fn world_mass(&self, object: StableId) -> Outcome<f32> {
        self.world_read(object, |held: &Crate| held.mass)
    }
}

#[test]
fn an_edit_through_its_track_reaches_the_world() -> Outcome {
    let mut bench = Bench::open()?;
    assert_eq!(bench.world_mass(CRATE)?, 2.0);
    let weighed = bench.call(
        "test.crate.mass.set",
        r#"{"document": "1v1", "second": false, "along": false, "label": "", "mass": 7.5}"#,
    )?;
    assert_eq!(weighed.status, Status::Done, "{:?}", weighed.error);
    assert!(weighed.undo.is_some(), "the envelope names its step");
    assert_eq!(bench.world_mass(CRATE)?, 7.5);
    // The undo changes the document; the world follows at the next edit of the track.
    let undone = bench.call("history.undo", r#"{"document": "1v1"}"#)?;
    assert_eq!(undone.status, Status::Done, "{:?}", undone.error);
    let other = bench.call(
        "test.crate.mass.set",
        r#"{"document": "1v1", "second": true, "along": false, "label": "", "mass": 1.25}"#,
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
        r#"{"document": "2v1", "second": false, "along": false, "label": "", "mass": 7.5}"#,
    )?;
    let error = refused.error.ok_or("a refusal")?;
    assert_eq!(error.0.code.as_str(), "scene.wrong_track");
    assert_eq!(bench.world_mass(CRATE)?, 2.0);
    Ok(())
}

/// A step whose undo goes on at each boundary, and changes nothing.
struct Endless;

impl UndoEntry for Endless {
    fn label(&self) -> &'static str {
        "test.endless"
    }
    fn bytes(&self) -> usize {
        0
    }
    fn keys(&self) -> &[ChangeKey] {
        &[]
    }
    fn takes_several_boundaries(&self) -> bool {
        true
    }
    fn revert(
        &self,
        _target: &mut dyn DocumentAccess,
        _ctx: &mut UndoCtx<'_>,
    ) -> Result<UndoProgress, CommandError> {
        Ok(UndoProgress::Continue)
    }
    fn reapply(
        &self,
        _target: &mut dyn DocumentAccess,
        _ctx: &mut UndoCtx<'_>,
    ) -> Result<UndoProgress, CommandError> {
        Ok(UndoProgress::Done)
    }
    fn absorb(&mut self, _next: &dyn UndoEntry) -> bool {
        false
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// An edit that reaches a document whose undo goes on is refused before it changes it: no step
/// could be recorded, and the change could not be undone.
#[test]
fn an_edit_during_an_undo_changes_nothing() -> Outcome {
    let mut bench = Bench::open()?;
    let scope = StepScope {
        invocation: InvocationId::NONE,
        group: StepGroup::Call,
        label: "test.endless",
        author: Author {
            kind: AuthorKind::Person,
            id: AuthorId(0),
        },
    };
    let document = document_id(1);
    bench.history.record(&scope, document, Box::new(Endless))?;
    let documents = &mut bench.track.documents;
    let undone = bench.history.undo(
        document,
        UndoRequest::Last,
        documents,
        UndoCall::at(TickIndex(0)),
    )?;
    assert!(undone.unfinished);
    let revision = |bench: &mut Bench| {
        let access = bench.track.documents.get_mut(document);
        access.map(|access| access.revision())
    };
    let before = revision(&mut bench);
    let refused = bench.call(
        "test.crate.mass.set",
        r#"{"document": "1v1", "second": false, "along": false, "label": "", "mass": 7.5}"#,
    )?;
    assert_eq!(refused.status, Status::Failed);
    assert_eq!(revision(&mut bench), before);
    assert_eq!(bench.world_mass(CRATE)?, 2.0);
    Ok(())
}

/// A batch all or nothing put back leaves the document able to redo what was undone before it, as
/// the history says; one that ends well does not.
#[test]
fn a_batch_put_back_leaves_the_document_able_to_redo() -> Outcome {
    const WEIGH: &str = "test.crate.mass.set";
    let weigh = |document: &str, mass: f32| {
        format!(
            r#"{{"document": "{document}", "second": false, "along": false, "label": "", "mass": {mass}}}"#
        )
    };
    for fails in [true, false] {
        let mut bench = Bench::open()?;
        let edited = bench.call(WEIGH, &weigh("1v1", 7.5))?;
        assert_eq!(edited.status, Status::Done, "{:?}", edited.error);
        let undone = bench.call("history.undo", r#"{"document": "1v1"}"#)?;
        assert_eq!(undone.status, Status::Done, "{:?}", undone.error);
        // The last step names a document that is not open, when the batch must fail.
        let last = if fails { "9v9" } else { "1v1" };
        let steps = [("1v1", 3.0), ("1v1", 4.0), (last, 5.0)]
            .map(|(document, mass)| {
                format!(
                    r#"{{"name": "{WEIGH}", "args": {}}}"#,
                    weigh(document, mass)
                )
            })
            .join(", ");
        let batch = format!(r#"{{"atomic": true, "steps": [{steps}]}}"#);
        let answer = bench.call("command.run_batch", &batch)?;
        let redone = bench.call("history.redo", r#"{"document": "1v1"}"#)?;
        // The world follows the undos and the redos at the next edit.
        bench.call(WEIGH, &weigh("1v1", 0.0))?;
        let undone = bench.call("history.undo", r#"{"document": "1v1"}"#)?;
        assert_eq!(undone.status, Status::Done, "{:?}", undone.error);
        bench.call(
            WEIGH,
            r#"{"document": "1v1", "second": true, "along": false, "label": "", "mass": 1.0}"#,
        )?;
        if fails {
            assert_eq!(answer.status, Status::Failed, "{answer:?}");
            assert_eq!(redone.status, Status::Done, "{:?}", redone.error);
            assert_eq!(bench.world_mass(CRATE)?, 7.5);
        } else {
            assert_eq!(answer.status, Status::Done, "{:?}", answer.error);
            assert_eq!(redone.status, Status::Unchanged, "{redone:?}");
            assert_eq!(bench.world_mass(CRATE)?, 5.0);
        }
    }
    Ok(())
}

#[test]
fn the_same_value_again_walks_no_projection() -> Outcome {
    let mut bench = Bench::open()?;
    let weigh = r#"{"document": "1v1", "second": false, "along": false, "label": "", "mass": 7.5}"#;
    let weighed = bench.call("test.crate.mass.set", weigh)?;
    assert_eq!(weighed.status, Status::Done, "{:?}", weighed.error);
    // The same mass again, out of a gesture, nothing left to follow: the plan and the write
    // reach the document, the world does not follow.
    bench.track.documents_reached = 0;
    let again = bench.call("test.crate.mass.set", weigh)?;
    assert_eq!(again.status, Status::Done, "{:?}", again.error);
    assert!(again.undo.is_none(), "no step");
    assert_eq!(bench.track.documents_reached, 2);
    assert_eq!(bench.world_mass(CRATE)?, 7.5);
    Ok(())
}

#[test]
fn a_gesture_going_on_through_its_track_allocates_nothing() -> Outcome {
    let mut bench = Bench::open()?;
    let opened = bench.call("gesture.open", r#"{"label":"drag","document":"1v1"}"#)?;
    assert_eq!(opened.status, Status::Done, "{:?}", opened.error);
    // A drag of the crate: the first value makes the step of the gesture; the next ones warm
    // the buffers of the document, of its projection and of the world.
    let drag = |x: f32| {
        format!(
            r#"{{"document": "1v1", "second": false, "along": true, "label": "", "mass": {x}}}"#
        )
    };
    for x in [1.0, 2.0, 3.0, 4.0] {
        let dragged = bench.call("test.crate.mass.set", &drag(x))?;
        assert_eq!(dragged.status, Status::Done, "{:?}", dragged.error);
    }
    EDIT_ALLOCATIONS.with(|cell| cell.set(None));
    let dragged = bench.call("test.crate.mass.set", &drag(5.0))?;
    assert_eq!(dragged.status, Status::Done, "{:?}", dragged.error);
    let counted = EDIT_ALLOCATIONS
        .with(Cell::take)
        .ok_or("the edit ran on the thread of the test")?;
    assert_eq!(
        counted, 0,
        "a gesture that goes on allocates nothing, its plan, its change, its step joined and the \
         world following it included"
    );
    assert_eq!(bench.world_position(CRATE)?, [5.0, 0.0, 0.0]);
    // A field that holds a text, renamed letter by letter: once started, a new label that fits
    // the room of the old one is written in place everywhere — the copy, the document, the
    // buffer of the projection, the world — and allocates nothing. A longer one grows each of
    // those texts once.
    let name = |label: &str| {
        format!(
            r#"{{"document": "1v1", "second": false, "along": false, "label": "{label}", "mass": 0.0}}"#
        )
    };
    for label in ["crate 1", "crate 2", "crate 3", "crate 4"] {
        let named = bench.call("test.crate.mass.set", &name(label))?;
        assert_eq!(named.status, Status::Done, "{:?}", named.error);
    }
    EDIT_ALLOCATIONS.with(|cell| cell.set(None));
    let named = bench.call("test.crate.mass.set", &name("crate 5"))?;
    assert_eq!(named.status, Status::Done, "{:?}", named.error);
    let counted = EDIT_ALLOCATIONS
        .with(Cell::take)
        .ok_or("the edit ran on the thread of the test")?;
    assert_eq!(counted, 0, "a text that fits its room is written in place");
    assert_eq!(bench.world_label(CRATE)?, "crate 5");
    Ok(())
}

/// A setting of the edits changed while a document is open reaches it at its next edit, at
/// the boundary of its track: the settings apply at once (`006-editions-annulation-et-reglages-de-scene.md` A29.35).
#[test]
fn a_setting_changed_reaches_an_open_document() -> Outcome {
    let mut bench = Bench::open()?;
    let changed = SceneEditSettings {
        projection_kept_rows: 7,
        copy_kept_bytes: 128,
        ..SceneEditSettings::default()
    };
    follow_edit_settings(&mut bench.track.world, &changed)?;
    let followed = |bench: &mut Bench| -> Outcome<SceneEditSettings> {
        Ok(bench
            .track
            .documents
            .get_mut(document_id(1))
            .and_then(|access| access.as_any_mut().downcast_mut::<EditedDocument>())
            .ok_or("the document")?
            .edit_settings()
            .clone())
    };
    assert_eq!(
        followed(&mut bench)?,
        SceneEditSettings::default(),
        "not before an edit"
    );
    let weighed = bench.call(
        "test.crate.mass.set",
        r#"{"document": "1v1", "second": false, "along": false, "label": "", "mass": 3.0}"#,
    )?;
    assert_eq!(weighed.status, Status::Done, "{:?}", weighed.error);
    assert_eq!(followed(&mut bench)?, changed);
    Ok(())
}
