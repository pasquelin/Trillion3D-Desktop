//! Comparison: the tree walk shared with the merge (`diff::tree`, which needs neither the
//! world nor the reflection), semantic entries with readable paths, and the validation of a
//! document.
//!
//! Written by the lot scene-L8 (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.11, §3.19, §9, §12).
//!
//! - **The walk** (`tree`): two or three syntax trees aligned by identity, table and key,
//!   leaf by leaf; the comparison walks two, the merge three. It compiles without the option
//!   `engine`.
//! - **The semantic comparison** (`SceneDiff`, `diff_trees`): each difference between two
//!   trees is a typed entry — an object added, removed, **moved**, **renamed**; a component
//!   added, removed, migrated; a field before and after; an override, a track, metadata,
//!   settings — with the readable path of its object on each side. A move gives one entry
//!   per key changed (parent, rank), never a removal and an addition. Its text form
//!   (`write_entry_line`) gives one line per entry, the same bytes for the same trees.
//! - **The validation** (`Validator`): the remarks of a reading, judged by the sorts a caller
//!   denies (`filled`, `unknown`, `orphaned`, `merge_conflict`, or any code); the conflicts of
//!   a merge kept in the file; on demand, whether a reading then a writing would change the
//!   file (`scene.not_canonical`).
//! - **The comparison of a projection** (`ProjectionDiff`): the fields of the components of
//!   role `authored` that differ between a document, its compositions resolved, and a world.

pub mod tree;

#[cfg(feature = "engine")]
mod entries;
#[cfg(feature = "engine")]
mod paths;
#[cfg(feature = "engine")]
mod projection;
#[cfg(feature = "engine")]
mod text;
#[cfg(feature = "engine")]
mod validate;

#[cfg(feature = "engine")]
pub use entries::{
    DiffEntry, DiffEntryKind, DiffReport, DiffWindow, PAGE_LIMIT, SceneDiff, diff_trees,
};
#[cfg(feature = "engine")]
pub use projection::{
    ProjectionDiff, ProjectionDiffReport, ProjectionDifference, ProjectionDifferenceKind,
};
#[cfg(feature = "engine")]
pub use text::write_entry_line;
#[cfg(feature = "engine")]
pub use validate::{DenyRule, RemarkSort, Validation, Validator, codes};
