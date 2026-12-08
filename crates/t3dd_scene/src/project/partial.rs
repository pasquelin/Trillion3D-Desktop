//! The partial projection (docs/design/scene.md §3.15, §3.20, « la charge différée »): a
//! deferred object (`load = "deferred"`) and what lies under it are left out of the world until
//! asked; `scene.projection.add {objects}` projects them into the world of the edit track of
//! their document, `scene.projection.remove {objects}` takes them back out.
//!
//! The node of the track only takes a snapshot of the document and of the documents it reads
//! (their canonical text, until the snapshots by page of the saving), with a copy of the map of
//! the objects already projected; a job of the background reads, resolves and plans the objects
//! asked, as a loading does (`LoadJob`); their handles are then reserved in slices at the node,
//! their batch filled off the frame, applied group by group. The objects asked are kept with the
//! document only once their projection is installed: a projection that fails or is cancelled
//! leaves nothing behind.

use std::sync::Arc;

use t3dd_base::{StableId, TrackId};
use t3dd_ecs::World;

use crate::compose::ResolveLimits;
use crate::document::{DocumentKey, DocumentLimits, DocumentWriter};
use crate::load::{LoadRequest, ModulesNotHosted};
use crate::migrate::MigrationRegistry;
use crate::project::error::ProjectionError;
use crate::project::map::ProjectionMap;
use crate::project::resource::{Projected, ProjectionOptions, SceneWorld};
use crate::settings::OnError;

/// What `scene.projection.add` asks of the node of the edit track of a document.
pub struct AddRequest {
    /// The document, edited in this world.
    pub document: DocumentKey,
    /// The deferred objects to project, with what lies under them.
    pub objects: Vec<StableId>,
    /// The migration steps of the present modules, which the reading and the resolution read.
    pub migrations: Arc<MigrationRegistry>,
    /// The bounds of the reading.
    pub document_limits: DocumentLimits,
    /// The bounds of the resolution.
    pub resolve_limits: ResolveLimits,
    /// How it is projected: edit.
    pub options: ProjectionOptions,
    /// The most errors reported in detail (`scene.load.max_reported_errors`).
    pub max_reported_errors: u32,
    /// The modules the host does not take.
    pub not_hosted: ModulesNotHosted,
}

/// What a loading of objects of a document already projected carries.
pub struct PartialLoad {
    /// The objects at the top of what is projected.
    pub roots: Vec<StableId>,
    /// The deferred objects already projected on demand, resolved with the roots.
    pub expanded: Vec<StableId>,
    /// The entities of the objects already projected.
    pub projected: ProjectionMap,
}

/// The snapshot that `request` asks of the node of `track`: the loading of its objects, for a
/// job of the background.
///
/// # Errors
///
/// `WrongTrack`: the document is not edited in this world; a document the writer refuses.
pub(crate) fn snapshot(
    world: &World,
    track: TrackId,
    request: AddRequest,
) -> Result<LoadRequest, ProjectionError> {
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
    let mut writer = DocumentWriter::new();
    let mut texts = Vec::with_capacity(sources.documents().len());
    for document in sources.documents() {
        let mut text = String::new();
        writer.write_text(document, &mut text)?;
        texts.push(text);
    }
    let text = if texts.is_empty() {
        String::new()
    } else {
        texts.remove(0)
    };
    Ok(LoadRequest {
        track,
        text,
        source_texts: texts,
        types: world.types().clone(),
        migrations: request.migrations,
        document_limits: request.document_limits,
        resolve_limits: request.resolve_limits,
        options: request.options,
        // A document edited always opens.
        on_error: OnError::Continue,
        max_reported_errors: request.max_reported_errors,
        not_hosted: request.not_hosted,
        partial: Some(PartialLoad {
            roots: request.objects,
            expanded: expanded.clone(),
            projected: map.clone(),
        }),
    })
}
