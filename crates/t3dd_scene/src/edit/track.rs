//! An edit called at the boundary of the edit track of its document (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/006-editions-annulation-et-reglages-de-scene.md
//! §3.15): the document lives in the world of that track, among the documents open there
//! (`OpenDocuments`, the resource the generic history reaches), and its one writer is that
//! boundary. An edit is made in three times, without a lock and, once warm, without a buffer
//! made again: (1) inside the closure on the open documents, the plan, the change, the step,
//! and the values the world must take copied into the projection buffer the document keeps,
//! taken out; (2) out of it, the buffer applied to the world; (3) a second closure gives the
//! buffer back, emptied. The world and the document are never borrowed together.

use t3dd_command::{
    CommandError, DocumentId, EditCtx, OpenDocuments, RecordedStep, Revision, UndoRef,
    with_resource, with_resource_mut,
};
use t3dd_ecs::World;

use crate::edit::changes::Edit;
use crate::edit::document::{Applied, EditedDocument};
use crate::edit::error::EditError;
use crate::edit::plan::Shown;
use crate::edit::projection::{Projected, Projection};
use crate::project::resource::SceneWorld;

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
/// edit refuses (`EditedDocument::apply`), nothing changed; `scene.edit_half_done` when an
/// edit refused midway could not be given back, the world following the document as it is,
/// no step recorded; what the history refuses.
pub fn edit_in_track(
    ctx: &mut EditCtx<'_>,
    document: DocumentId,
    edit: &Edit<'_>,
    label: &'static str,
) -> Result<EditDone, CommandError> {
    ctx.check_free(document)?;
    let gesture = ctx.gesture(document);
    // The settings of the edits as the module last gave the world (`follow_edit_settings`),
    // taken by the document when they changed; a world without the scene keeps those it has.
    let settings = with_resource::<SceneWorld, _>(&*ctx.world(), |scene| scene.edit.clone()).ok();
    // The plan, made once into the buffer of the projection, which the application reads: a
    // copy, or identities given again, draw from the source of the call as many as it counts,
    // handed out before the document is reached again (the two are not borrowed together).
    let count = with_resource_mut::<OpenDocuments, _>(ctx.world(), |documents| {
        let edited = edited(documents, document)?;
        if let Some(settings) = &settings {
            edited.follow_settings(settings);
        }
        let mut projection = edited.take_projection();
        let planned = edited.planned(edit, &mut projection.changes, Shown::No);
        let drawn = projection.changes.drawn();
        edited.put_projection(projection);
        planned.map(|()| drawn)
    })?
    .map_err(EditError::to_command)?;
    if count > ctx.ids().remaining() {
        return Err(EditError::IdentitiesUsedUp.to_command());
    }
    let mut ids = ctx.ids().split(count);
    let (applied, revision, followed) =
        with_resource_mut::<OpenDocuments, _>(ctx.world(), |documents| {
            let edited = edited(documents, document)?;
            let mut projection = edited.take_projection();
            let mut changes = core::mem::take(&mut projection.changes);
            let applied = edited.apply_planned(edit, label, gesture, &mut ids, &mut changes);
            projection.changes = changes;
            edited.put_projection(projection);
            Ok((applied, edited.document().revision(), edited.followed()))
        })?
        .map_err(EditError::to_command)?;
    let applied = match applied {
        Ok(applied) => applied,
        Err(EditError::HalfDone) => {
            // The document is as far as it got: the world follows it as it can, and the
            // half-done edit is what is said; a refusal of the projection never hides it, and
            // goes to the journal.
            if let Err(error) = follow(ctx, document) {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "{}: the world of the track did not follow the document of handle {} edited half way",
                    error.code().as_str(),
                    document.raw().index()
                );
            }
            return Err(EditError::HalfDone.to_command());
        }
        Err(error) => return Err(error.to_command()),
    };
    // The same value written again, out of a gesture, nothing left to follow: the world is
    // not walked (a value sent at each frame costs no projection).
    let quiet = matches!(applied, Applied::Unchanged) && gesture.is_none() && followed;
    // The step first: whatever the world then meets, the change can be undone.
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
    let projected = if quiet {
        Projected::default()
    } else {
        follow(ctx, document)?
    };
    Ok(EditDone {
        revision,
        step,
        projected,
    })
}

/// The world of the track follows what changed of `document` since it last did.
fn follow(ctx: &mut EditCtx<'_>, document: DocumentId) -> Result<Projected, CommandError> {
    let mut projection = with_resource_mut::<OpenDocuments, _>(ctx.world(), |documents| {
        let edited = edited(documents, document)?;
        let mut projection = edited.take_projection();
        match edited.fill_projection(&mut projection) {
            Ok(()) => Ok(projection),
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
    projected.map_err(EditError::to_command)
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
