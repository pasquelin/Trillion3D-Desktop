//! What the scene keeps in a world (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/006-editions-annulation-et-reglages-de-scene.md §3.15): a private resource of the
//! module, its type never exported, so that no system can declare access to it. In the world of
//! an edit track, the documents edited there with their maps; in any world a document is
//! projected into, its maps; and the work waiting for the scene node of the track: what its
//! boundary received (the ends of the background jobs, given back as internal
//! continuations), consumed by its scene node. One writer at a time, by possession of the
//! world: the boundary of the track, or its scene node.

use std::collections::VecDeque;
use std::sync::Arc;

use t3dd_base::StableId;
use t3dd_collections::SequencedRing;
use t3dd_command::Revision;
use t3dd_ecs::{
    CreationBatch, EcsError, EntityHandle, FrozenTypes, Resource, ResourceDecl, ResourceSet, World,
};
use t3dd_reflect::{TypeDesc, ValueKind};

use crate::compose::Resolution;
use crate::document::{Document, DocumentKey};
use crate::load::LoadReport;
use crate::project::error::ProjectionError;
use crate::project::map::ProjectionMap;
use crate::project::partial::AddRequest;
use crate::project::plan::ProjectionPlan;
use crate::project::slices::SliceRecord;
use crate::project::sources::ProjectionSources;
use crate::settings::{Resume, Reveal, SceneEditSettings, SceneLoadSettingSets, StableIds};

/// Fixed (format): the name of the module the resources of the scene belong to.
pub(crate) const SCENE_MODULE: &str = "scene";

/// Fixed (format): the description of the private resource of the scene in a world.
static SCENE_WORLD_DESC: TypeDesc = TypeDesc::opaque(
    core::any::TypeId::of::<SceneWorld>(),
    "scene.world_state",
    ValueKind::Composite,
    None,
);

/// The resources of the module `scene` in a world: its private state. The descriptor of the
/// module declares this set (lot scene-L7); a world without it holds no scene.
pub static SCENE_RESOURCES: ResourceSet = ResourceSet {
    module: SCENE_MODULE,
    resources: &[<SceneWorld as Resource>::DECL],
    events: &[],
};

/// Whether a document is projected to be edited (its document lives in the world) or played
/// (only its entities do).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ProjectionMode {
    /// The world of the edit track of the document: it holds the document.
    Edit,
    /// A world that plays the document: only its entities.
    Play,
}

/// How a projection is shown and ended, read from the settings of the track and from the
/// caller when the loading was asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ProjectionOptions {
    /// Edit or play.
    pub mode: ProjectionMode,
    /// What the world shows while the groups come (`scene.load.reveal`).
    pub reveal: Reveal,
    /// When a track made for the document starts to play (`scene.load.resume`).
    pub resume: Resume,
    /// Whether the entities carry their identity (`scene.play.stable_ids`).
    pub identities: StableIds,
    /// Whether the track was made for this document, and is paused until the scene resumes
    /// it.
    pub made_for_it: bool,
    /// Whether the track is paused while the projection is applied: only then may `at_once`
    /// go past the budget of the node.
    pub paused: bool,
    /// The entities the scene node reserves between two looks at its deadline
    /// (`scene.load.reserve_chunk`).
    pub reserve_chunk: u32,
}

impl ProjectionOptions {
    /// The options `settings` give a projection in `mode` (the values the registry resolved
    /// for the track), for a track made for the document or not, paused or not. A document
    /// edited always keeps its identities: `scene.play.stable_ids` is read in play only.
    pub fn from_settings(
        settings: &SceneLoadSettingSets,
        mode: ProjectionMode,
        (made_for_it, paused): (bool, bool),
    ) -> Self {
        Self {
            mode,
            reveal: settings.load.reveal,
            resume: settings.load.resume,
            identities: match mode {
                ProjectionMode::Edit => StableIds::Keep,
                ProjectionMode::Play => settings.play.stable_ids,
            },
            made_for_it,
            paused,
            reserve_chunk: settings.load.reserve_chunk,
        }
    }
}

/// A projection prepared off the frame (`load::LoadJob`, or a projection asked of a document
/// already open): the document resolved and the plan of its rows. Owned, it travels from the
/// background to the track, then back to the background to be filled, then to the track.
pub struct PreparedProjection {
    /// The document projected.
    pub document: DocumentKey,
    /// The documents the resolution reads: the one projected first. In edit mode, the first
    /// is installed in the world once its projection is applied.
    pub sources: Arc<ProjectionSources>,
    /// The document resolved.
    pub resolution: Resolution,
    /// The rows to create, in groups.
    pub plan: ProjectionPlan,
    /// The types of the world it is projected into, frozen: those the plan was made under.
    pub types: Arc<FrozenTypes>,
    /// How it is shown and ended.
    pub options: ProjectionOptions,
    /// The objects at the top of a partial projection (`scene.projection.add`); empty for a
    /// whole projection.
    pub roots: Vec<StableId>,
    /// For a partial projection, the entities of the objects already projected, the version
    /// the world held when it was asked: the parents of its roots and the targets of its
    /// references.
    pub projected: Option<Arc<ProjectionMap>>,
    /// For a partial projection, the revision of the document it was made from: a result of a
    /// revision the document has left is refused and made again.
    pub revision: Option<Revision>,
    /// What its loading reported; empty for a projection of a document already open.
    pub report: LoadReport,
}

/// A projection whose batch is filled with its reserved handles: what the scene node of the
/// track applies, group by group.
pub struct FilledProjection {
    /// The projection.
    pub prepared: Box<PreparedProjection>,
    /// The handle of each object of the plan, in its order.
    pub handles: Vec<EntityHandle>,
    /// The batch.
    pub batch: CreationBatch,
    /// The references written dangling: objects the world does not hold.
    pub dangling: u64,
    /// The entity of each object of the plan, made off the frame from the handles reserved in
    /// advance: the node only takes out the rows the world refused.
    pub made: ProjectionMap,
}

/// The number a work received by the node of a track takes when it is deposited: what a
/// cancellation names (`TrackWork::Cancel`). Drawn per world, in the order of the deposits.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WorkNumber(pub u64);

/// The works deposited for the node and not yet taken, each with its number, and the count of
/// cancellations among them: a work about to begin looks for its cancellation only when one
/// waits.
#[derive(Default)]
pub(crate) struct Inbox {
    works: VecDeque<(WorkNumber, TrackWork)>,
    cancels: u32,
}

impl Inbox {
    /// Adds `work`, of `number`, at the end.
    pub(crate) fn push(&mut self, number: WorkNumber, work: TrackWork) {
        if matches!(work, TrackWork::Cancel(_)) {
            self.cancels = self.cancels.saturating_add(1);
        }
        self.works.push_back((number, work));
    }

    /// Takes the work at `at` out, the first by default.
    pub(crate) fn take(&mut self, at: usize) -> Option<(WorkNumber, TrackWork)> {
        let taken = self.works.remove(at)?;
        if matches!(taken.1, TrackWork::Cancel(_)) {
            self.cancels = self.cancels.saturating_sub(1);
        }
        Some(taken)
    }

    /// The works, in their order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &(WorkNumber, TrackWork)> {
        self.works.iter()
    }

    /// The place of the first work that `wanted` accepts.
    pub(crate) fn position(
        &self,
        wanted: impl FnMut(&(WorkNumber, TrackWork)) -> bool,
    ) -> Option<usize> {
        self.works.iter().position(wanted)
    }

    /// Whether no work waits.
    pub(crate) fn is_empty(&self) -> bool {
        self.works.is_empty()
    }

    /// Whether a cancellation waits.
    pub(crate) fn has_cancels(&self) -> bool {
        self.cancels > 0
    }
}

/// What the scene node of a track receives, deposited by its boundary.
pub enum TrackWork {
    /// A projection prepared: its handles to reserve.
    Prepared(Box<PreparedProjection>),
    /// A projection filled: its batch to apply.
    Filled(Box<FilledProjection>),
    /// The filling of a projection ended off the frame without its batch: the node gives back
    /// the handles it reserved for it.
    FillFailed {
        /// The document.
        document: DocumentKey,
    },
    /// Stop the work of that number (`deposit` gave it): what it applied is taken back out of
    /// the world, what it reserved given back.
    Cancel(WorkNumber),
    /// Take a projected document out of the world: its entities destroyed by slices, its
    /// document (edit mode) closed.
    Unload(DocumentKey),
    /// Take some objects of a projected document out of the world, with everything under
    /// them (`scene.projection.remove`).
    Remove {
        /// The document.
        document: DocumentKey,
        /// The objects at the top of what goes.
        objects: Vec<StableId>,
    },
    /// Project deferred objects of a document edited in this world, with everything under
    /// them (`scene.projection.add`).
    Add(Box<AddRequest>),
    /// The preparation of a partial projection ended before reaching the track: refused
    /// (`Some`), or cancelled or dropped (`None`).
    PrepareFailed {
        /// The document.
        document: DocumentKey,
        /// Why, when it was refused.
        error: Option<ProjectionError>,
    },
}

impl TrackWork {
    /// The document it works for.
    pub(crate) fn document(&self) -> Option<DocumentKey> {
        match self {
            Self::Prepared(prepared) => Some(prepared.document),
            Self::Filled(filled) => Some(filled.prepared.document),
            Self::FillFailed { document }
            | Self::PrepareFailed { document, .. }
            | Self::Unload(document)
            | Self::Remove { document, .. } => Some(*document),
            Self::Add(request) => Some(request.document),
            Self::Cancel(_) => None,
        }
    }
}

/// A document projected into this world.
pub(crate) struct Projected {
    /// The document.
    pub(crate) key: DocumentKey,
    /// In the world of its edit track, the document (first) and the documents its resolution
    /// reads, as a shared frozen version: a partial projection takes a counted reference, never
    /// a copy (`005-projection-chargement-et-enregistrement.md` A27.5). A document played keeps none (§3.12). This is no data of
    /// the game, which the rule against counted references aims at.
    pub(crate) sources: Option<Arc<ProjectionSources>>,
    /// Its entities.
    pub(crate) map: Arc<ProjectionMap>,
    /// The deferred objects projected on demand, sorted: resolved, with what lies under them.
    pub(crate) expanded: Arc<Vec<StableId>>,
}

/// The private state of the scene in a world.
pub(crate) struct SceneWorld {
    /// The documents projected into this world.
    pub(crate) projected: Vec<Projected>,
    /// The work received, in the order of its arrival.
    pub(crate) inbox: Inbox,
    /// The work under way at the node, one projection or unloading at a time.
    pub(crate) under_way: crate::project::apply::Current,
    /// The number the next work deposited takes.
    pub(crate) next_work: u64,
    /// The types of the world, frozen, taken when the scene is installed and again after a
    /// rekeying of the world: what a loading of objects is given, by a counted reference.
    pub(crate) types: Arc<FrozenTypes>,
    /// The settings of the edits (`scene.edit.*`) as the module last gave them: each document
    /// edited in this world follows them at its next edit (`follow_edit_settings`).
    pub(crate) edit: SceneEditSettings,
    /// What each passage of the node did, once asked for (`record_slices`).
    pub(crate) slices: Option<SequencedRing<SliceRecord>>,
}

impl Resource for SceneWorld {
    const DECL: &'static ResourceDecl = &ResourceDecl::opaque::<Self>(&SCENE_WORLD_DESC);
}

impl SceneWorld {
    fn new(types: Arc<FrozenTypes>) -> Self {
        Self {
            projected: Vec::new(),
            inbox: Inbox::default(),
            under_way: None,
            next_work: 0,
            types,
            edit: SceneEditSettings::default(),
            slices: None,
        }
    }

    /// The projection of the document `key`.
    pub(crate) fn find(&self, key: DocumentKey) -> Option<&Projected> {
        self.projected.iter().find(|found| found.key == key)
    }

    /// The projection of the document `key`, to change.
    pub(crate) fn find_mut(&mut self, key: DocumentKey) -> Option<&mut Projected> {
        self.projected.iter_mut().find(|found| found.key == key)
    }
}

/// Places in `world` the private state of the scene, empty: the `start` of the module in that
/// world. A world that already holds it keeps what it holds.
///
/// # Errors
///
/// `UnknownType` when the types of the world do not declare `SCENE_RESOURCES`.
pub fn install(world: &mut World) -> Result<(), EcsError> {
    if world.resource::<SceneWorld>().is_ok() {
        return Ok(());
    }
    // Shared from here on; a rekeying of the world changes them, and the next loading of
    // objects takes the new ones (`snapshot`).
    let types = Arc::new(world.types().clone());
    world.insert_resource(SceneWorld::new(types))
}

/// Gives `world`, the world of an edit track, the settings of the edits the registry resolved
/// (`scene.edit.*`, applied at once): what the module does when their values change. Each
/// document edited there takes them at its next edit, at the boundary of the track
/// (`edit_in_track`); a buffer already grown keeps its room until its next use.
///
/// # Errors
///
/// `UnknownType` when the scene is not installed in `world` (`install`).
pub fn follow_edit_settings(
    world: &mut World,
    settings: &SceneEditSettings,
) -> Result<(), EcsError> {
    let mut held = world.resource_mut::<SceneWorld>()?;
    if held.edit != *settings {
        held.edit.clone_from(settings);
    }
    Ok(())
}

/// Deposits `work` for the scene node of the track of `world`: what its boundary does with
/// the end of a background job of the scene, given back as an internal continuation. The
/// caller then raises the flag of the track (`PendingFlags::raise`), so that the conductor asks
/// for its service batch. The number of the work, which its cancellation names
/// (`TrackWork::Cancel`).
///
/// # Errors
///
/// The world holds no state of the scene (`install` first).
pub fn deposit(world: &mut World, work: TrackWork) -> Result<WorkNumber, EcsError> {
    let mut state = world.resource_mut::<SceneWorld>()?;
    let number = WorkNumber(state.next_work);
    state.next_work = state.next_work.saturating_add(1);
    state.inbox.push(number, work);
    Ok(number)
}

/// The entity of the object `id` of the document `document` in `world`, when it is projected
/// there.
pub fn entity_of(world: &World, document: DocumentKey, id: StableId) -> Option<EntityHandle> {
    let state = world.resource::<SceneWorld>().ok()?;
    state.find(document)?.map.entity(id)
}

/// Calls `read` with the map of the objects of the document `document` projected into
/// `world`, or `None` when it is not: one look-up for every identity `read` asks of it.
pub(crate) fn with_projection_map<R>(
    world: &World,
    document: DocumentKey,
    read: impl FnOnce(Option<&ProjectionMap>) -> R,
) -> R {
    let state = world.resource::<SceneWorld>().ok();
    read(
        state
            .as_ref()
            .and_then(|state| state.find(document))
            .map(|found| &*found.map),
    )
}

/// The count of objects of the document `document` projected into `world`.
pub fn projected_len(world: &World, document: DocumentKey) -> usize {
    world
        .resource::<SceneWorld>()
        .ok()
        .and_then(|state| state.find(document).map(|found| found.map.len()))
        .unwrap_or(0)
}

/// Calls `read` with the document `document` edited in `world`, when this world holds it.
/// Whether it does.
pub fn with_document(
    world: &World,
    document: DocumentKey,
    read: &mut dyn FnMut(&Document),
) -> bool {
    let Ok(state) = world.resource::<SceneWorld>() else {
        return false;
    };
    match state
        .find(document)
        .and_then(|found| found.sources.as_deref())
        .and_then(ProjectionSources::main)
    {
        Some(found) => {
            read(found);
            true
        }
        None => false,
    }
}

/// Whether the scene node of the track of `world` has work it can do now: work received, or
/// under way and not waiting for a job of the background (whose end, deposited, is work
/// received).
pub fn has_work(world: &World) -> bool {
    world
        .resource::<SceneWorld>()
        .is_ok_and(|state| crate::project::apply::ready(state.under_way.as_ref(), &state.inbox))
}
