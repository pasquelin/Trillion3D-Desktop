//! An edit called at the boundary of the edit track of its document (docs/design/scene.md
//! §3.15): the document lives in the world of that track, among the documents open there
//! (`OpenDocuments`, the resource the generic history reaches), and its one writer is that
//! boundary. An edit is made in three times, without a lock and, once warm, without a buffer
//! made again: (1) inside the closure on the open documents, the plan, the change, the step,
//! and the values the world must take copied into the projection buffer the document keeps,
//! taken out; (2) out of it, the buffer applied to the world; (3) a second closure gives the
//! buffer back, emptied. The world and the document are never borrowed together.

use t3dd_command::{
    CommandError, DocumentId, EditCtx, OpenDocuments, RecordedStep, Revision, UndoRef,
    with_resource_mut,
};
use t3dd_ecs::World;

use crate::edit::changes::{ChangeSet, Edit};
use crate::edit::document::{Applied, EditedDocument};
use crate::edit::error::EditError;
use crate::edit::projection::{Projected, Projection};

/// What the caller of an edit receives, besides its envelope (§3.15): the revision of the
/// document after it, its step, and what the world took.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EditDone {
    /// The revision of the document after the edit.
    pub revision: Revision,
    /// The step recorded; `None` for an edit that changed nothing.
    pub step: Option<RecordedStep>,
    /// What the world of the track took.
    pub projected: Projected,
}

/// Applies `edit` to `document`, made by the command `label`, from the `edit` handler of that
/// command at the boundary of the document's edit track: the change, its step recorded (joined
/// to the open gesture of the call when there is one), and the world of the track following
/// what changed since it last did, undos and redos included.
///
/// # Errors
///
/// `scene.wrong_track` when the document is not edited in the world of this track; what the
/// edit refuses (`EditedDocument::apply`), nothing changed; what the history refuses.
pub fn edit_in_track(
    ctx: &mut EditCtx<'_>,
    document: DocumentId,
    edit: &Edit<'_>,
    label: &'static str,
) -> Result<EditDone, CommandError> {
    let gesture = ctx.gesture(document);
    // A copy, or identities given again, draw from the source of the call: as many as the
    // plan counts, handed out before the document is reached (the two are not borrowed
    // together).
    let count = match edit {
        Edit::CopyObjects { .. } | Edit::SetIdentity { .. } => {
            with_resource_mut::<OpenDocuments, _>(ctx.world(), |documents| {
                let mut changes = ChangeSet::new();
                edited(documents, document)?.plan(edit, &mut changes)?;
                Ok(changes.drawn())
            })?
            .map_err(EditError::to_command)?
        }
        _ => 0,
    };
    if count > ctx.ids().remaining() {
        return Err(EditError::IdentitiesUsedUp.to_command());
    }
    let mut ids = ctx.ids().split(count);
    let (applied, revision, mut projection) =
        with_resource_mut::<OpenDocuments, _>(ctx.world(), |documents| {
            let edited = edited(documents, document)?;
            let mut projection = edited.take_projection();
            let mut changes = core::mem::take(&mut projection.changes);
            let applied = edited.apply(edit, label, gesture, &mut ids, &mut changes);
            projection.changes = changes;
            let filled = applied.and_then(|applied| {
                edited.fill_projection(&mut projection)?;
                Ok(applied)
            });
            match filled {
                Ok(applied) => Ok((applied, edited.document().revision(), projection)),
                Err(error) => {
                    edited.put_projection(projection);
                    Err(error)
                }
            }
        })?
        .map_err(EditError::to_command)?;
    let projected = project(ctx, &mut projection);
    with_resource_mut::<OpenDocuments, _>(ctx.world(), |documents| {
        if let Ok(edited) = edited(documents, document) {
            edited.put_projection(projection);
        }
    })?;
    let projected = projected.map_err(EditError::to_command)?;
    let step = match Applied::into_entry(applied) {
        Some(entry) => {
            let recorded = ctx.record_step(document, entry)?;
            ctx.pushed(UndoRef {
                document,
                step: recorded.step,
            });
            Some(recorded)
        }
        None => None,
    };
    Ok(EditDone {
        revision,
        step,
        projected,
    })
}

/// The world of the track takes `projection`; a track whose world is no world of entities
/// (a host without one) shows nothing of the document.
fn project(ctx: &mut EditCtx<'_>, projection: &mut Projection) -> Result<Projected, EditError> {
    match ctx.world().as_any_mut().downcast_mut::<World>() {
        Some(world) => projection.apply(world),
        None => Ok(projection.apply_nowhere()),
    }
}

/// The document `document`, edited in this world.
fn edited(
    documents: &mut OpenDocuments,
    document: DocumentId,
) -> Result<&mut EditedDocument, EditError> {
    documents
        .get_mut(document)
        .and_then(|access| access.as_any_mut().downcast_mut::<EditedDocument>())
        .ok_or(EditError::WrongTrack)
}
