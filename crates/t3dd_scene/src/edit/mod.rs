//! Edits and undo steps: the edits as data, their plan and their change sets, the steps of
//! undo of a scene and their inverses, the gestures (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/006-editions-annulation-et-reglages-de-scene.md §3.14, §3.15, §4).
//!
//! Written by the lot scene-L5.
//!
//! - **An edit is data** (`Edit`); **its plan is pure** (`EditedDocument::plan`): what it
//!   would change (`ChangeSet`), or why it is refused, before anything changes. The dry run shows the plan.
//! - **The application** (`EditedDocument::apply`) makes the change, all or nothing, and gives
//!   the step to record in the generic history of `t3dd_command` (`Applied::into_entry`).
//! - **A step keeps the state before** (`SceneStep`): the old value of a field, inside the
//!   step for the common kinds (one allocation, the box of the step), the component, name or
//!   place of before, the subtree removed. The state after, which a redo needs, is taken
//!   when the step is undone into the redo stack of the document: undo is linear, so the
//!   document then holds exactly what the step left.
//! - **A gesture is one step**: a gesture that writes again the fields its step holds records
//!   a marker of no size (`GestureGoesOn`), which its step takes in place, and allocates
//!   nothing; new fields join the step with their old values.
//! - **The document is the side the history reaches** (`EditedDocument`, `DocumentAccess`):
//!   its revision, the expectations of a conditional call.

mod changes;
mod document;
mod error;
pub(crate) mod kept;
mod plan;
mod projection;
mod step;
mod track;

pub use changes::{
    Change, ChangeKind, ChangeSet, Edit, IdentityScope, LeavingBlock, NewObject, WorldValue,
};
pub use document::{Applied, EditedDocument};
pub use error::{EditError, codes};
pub use projection::Projected;
pub use step::{GestureGoesOn, SceneStep};
pub use track::{EditDone, edit_in_track};
