//! The partial projection (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/006-editions-annulation-et-reglages-de-scene.md §3.15, §3.20, « la charge différée »): a
//! deferred object (`load = "deferred"`) and what lies under it are left out of the world until
//! asked; `scene.projection.add {objects}` projects them into the world of the edit track of
//! their document, `scene.projection.remove {objects}` takes them back out.
//!
//! The documents a world edits, its map and its objects projected on demand are held as shared
//! frozen versions (`005-projection-chargement-et-enregistrement.md` A27.5): the node of the track only takes a counted reference
//! to each and notes the revision of the document — a work that does not grow with the
//! document — and a job of the background resolves and plans the objects asked from these
//! versions, as a loading does (`LoadJob`). A result made from a revision the document has since
//! left is refused, and the job started again on the version of the day. Their handles are then
//! reserved in slices at the node, their batch filled off the frame, applied group by group. The
//! objects asked are kept with the document only once their projection is installed: a
//! projection that fails or is cancelled leaves nothing behind.

use std::sync::Arc;

use t3dd_base::{StableId, TrackId};
use t3dd_command::Revision;
use t3dd_ecs::World;

use crate::compose::ResolveLimits;
use crate::document::{DocumentKey, DocumentLimits};
use crate::format::syntax::SceneText;
use crate::load::{LoadRequest, ModulesNotHosted};
use crate::migrate::MigrationRegistry;
use crate::project::error::ProjectionError;
use crate::project::map::ProjectionMap;
use crate::project::resource::{Projected, ProjectionOptions, SceneWorld};
use crate::project::sources::ProjectionSources;
use crate::settings::OnError;

/// What `scene.projection.add` asks of the node of the edit track of a document.
#[derive(Clone)]
pub struct AddRequest {
    /// The document, edited in this world.
    pub document: DocumentKey,
    /// The deferred objects to project, with what lies under them: shared with the loading it
    /// asks, never copied.
    pub objects: Arc<[StableId]>,
    /// The migration steps of the present modules, which the resolution reads.
    pub migrations: Arc<MigrationRegistry>,
    /// The bounds of the reading.
    pub document_limits: DocumentLimits,
    /// The bounds of the resolution.
    pub resolve_limits: ResolveLimits,
    /// How it is projected: edit.
    pub options: ProjectionOptions,
    /// The most errors reported in detail (`scene.load.max_reported_errors`).
    pub max_reported_errors: u32,
    /// The modules the host does not take, shared.
    pub not_hosted: Arc<ModulesNotHosted>,
}

/// What a loading of objects of a document already projected carries: shared frozen versions,
/// never copies.
pub struct PartialLoad {
    /// The document.
    pub document: DocumentKey,
    /// The objects at the top of what is projected, as asked.
    pub roots: Arc<[StableId]>,
    /// The documents the resolution reads, the one projected first, as the world holds them.
    pub sources: Arc<ProjectionSources>,
    /// The deferred objects already projected on demand, resolved with the roots.
    pub expanded: Arc<Vec<StableId>>,
    /// The entities of the objects already projected.
    pub projected: Arc<ProjectionMap>,
    /// The revision of the document the job works on.
    pub revision: Revision,
}

/// The loading that `request` asks of the node of `track`, for a job of the background: counted
/// references to the frozen versions the world holds, and the revision of the document. Its work
/// does not grow with the document.
///
/// # Errors
///
/// `WrongTrack`: the document is not edited in this world.
pub(crate) fn snapshot(
    world: &mut World,
    track: TrackId,
    request: &AddRequest,
) -> Result<LoadRequest, ProjectionError> {
    // The types a rekeying of the world gave since the last are shared in their turn: copied
    // once per rekeying, never per loading.
    if world.resource::<SceneWorld>()?.types.stamp() != world.types().stamp() {
        let types = Arc::new(world.types().clone());
        world.resource_mut::<SceneWorld>()?.types = types;
    }
    let state = world.resource::<SceneWorld>()?;
    let Some(Projected {
        sources: Some(sources),
        map,
        expanded,
        ..
    }) = state.find(request.document)
    else {
        return Err(ProjectionError::WrongTrack);
    };
    let revision = sources
        .main()
        .map(crate::document::Document::revision)
        .ok_or(ProjectionError::WrongTrack)?;
    Ok(LoadRequest {
        track,
        text: SceneText::default(),
        source_texts: Vec::new(),
        types: Arc::clone(&state.types),
        migrations: Arc::clone(&request.migrations),
        document_limits: request.document_limits,
        resolve_limits: request.resolve_limits,
        options: request.options,
        // A document edited always opens.
        on_error: OnError::Continue,
        max_reported_errors: request.max_reported_errors,
        // It reads no text.
        slices: None,
        not_hosted: Arc::clone(&request.not_hosted),
        admission: None,
        partial: Some(PartialLoad {
            document: request.document,
            roots: Arc::clone(&request.objects),
            sources: Arc::clone(sources),
            expanded: Arc::clone(expanded),
            projected: Arc::clone(map),
            revision,
        }),
    })
}

/// The revision of the document `document` edited in `world`, when it is.
pub(crate) fn revision_of(world: &World, document: DocumentKey) -> Option<Revision> {
    let state = world.resource::<SceneWorld>().ok()?;
    let sources = state.find(document)?.sources.as_ref()?;
    sources.main().map(crate::document::Document::revision)
}
