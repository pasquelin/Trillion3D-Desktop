//! The projection of a document into a world: targets, maps, initial and partial projection,
//! the handles reserved in slices, the batches filled off the frame, the scene node of a
//! track's service batch.
//!
//! Written by the lot scene-L4 (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.11, §3.12, §3.15, §3.18, §3.20).
//!
//! - **The plan** (`ProjectionPlan`): a resolved document, made into rows of a creation batch
//!   off the frame — its components of role `authored`, its identity, name and link to its
//!   parent —, in groups never cut, parents first; a deferred object is left out until asked.
//! - **The handles** (`HandleReservation`): reserved by the scene node of the track, the only
//!   place that holds the world, in slices under its budget.
//! - **The filling** (`BatchFill`, `FillJob`): off the frame, with the real handles, so that no
//!   reference is written at the application.
//! - **The application** (`apply_pending`, `SceneNode`): node S4 of the track's service batch,
//!   group by group, origin `Service { owner: "scene" }`; a cancellation takes back out what
//!   was made; an unloading destroys by slices the entities of its map, never walking the
//!   world.
//! - **The cells of a world** (`project_cell`): a pure function of the cooked content of a cell
//!   and of its delta, whose batch names its rows by their places, never by a handle of a world;
//!   it enters by the origin `Cell`, never by the node.
//! - **The state per world** (`SCENE_RESOURCES`): a private resource; the work for the node is
//!   deposited by the boundary of the track (`deposit`) and a flag per track tells the conductor
//!   (`PendingFlags`, `has_pending`).

mod apply;
mod cell;
mod error;
mod expanded;
mod feed;
mod jobs;
mod map;
mod node;
mod partial;
mod pending;
mod plan;
mod reserve;
pub(crate) mod resource;
mod slices;
mod sources;

pub use apply::{ApplyProgress, ProjectionFinished, SCENE_OWNER, SceneService, apply_pending};
pub use cell::{CellContext, CellDelta, CellSource, ProjectedCell, project_cell};
pub use error::{ProjectionError, codes};
pub use feed::{FillOrder, FillStep};
pub use jobs::{FillJob, WorkReturn};
pub use map::ProjectionMap;
pub use node::{SCENE_NODE, SceneNode};
pub use partial::{AddRequest, PartialLoad};
pub use pending::{PendingFlags, has_pending};
pub(crate) use plan::written_by_projection;
pub use plan::{BatchFill, FillInputs, PlanOptions, ProjectionPlan};
pub(crate) use resource::with_projection_map;
pub use resource::{
    FilledProjection, PreparedProjection, ProjectionMode, ProjectionOptions, SCENE_RESOURCES,
    TrackWork, WorkNumber, deposit, entity_of, follow_edit_settings, has_work, install,
    projected_len, with_document,
};
pub use slices::{SliceRecord, record_slices};
pub use sources::ProjectionSources;
