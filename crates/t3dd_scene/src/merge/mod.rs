//! The three-way merge of scene sources by identity, component and field, the conflicts kept
//! in the document, and the fallback to the text merge of git (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.19).
//! It needs neither the world nor the reflection: without the option `engine`, the tool `t3dd`
//! links it for the merge driver of git, on a machine where no game is built.
//!
//! - [`merge3`] merges three syntax trees; [`merge_texts`] three texts, a document or one of its
//!   shard files;
//! - [`MergeConflict`] is a conflict as data, which the result keeps in its tables
//!   `[[merge_conflict]]`; [`conflicts_of`] reads them;
//! - `merge_files` is the whole work of the merge driver: it reads the three files, merges them,
//!   hands over to the text merge of git what it cannot merge field by field, and writes the
//!   result.
//!
//! With the option `engine`, `commands` holds `scene.merge`, `scene.conflict.list` and
//! `scene.conflict.set`, which the module `scene` declares.

mod conflict;
mod error;
mod naming;
mod settle;
mod sides;
mod text;
mod three_way;

#[cfg(feature = "engine")]
mod apply;
#[cfg(feature = "engine")]
mod declared;
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
mod driver;
#[cfg(feature = "engine")]
mod files;
#[cfg(feature = "engine")]
mod forms;
#[cfg(feature = "engine")]
mod job;

pub use conflict::{
    ConflictKind, FILE_COMPONENT, INCLUDE_COMPONENT, META_COMPONENT, MergeConflict,
    REMOVED_COMPONENT, SETTINGS_PREFIX, VARIANT_COMPONENT, VARIANT_SEPARATOR, conflicts_of,
};
#[cfg(feature = "engine")]
pub use declared::commands;
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
pub use driver::{DriverOutcome, merge_files};
pub use error::{MergeError, codes};
#[cfg(feature = "engine")]
pub use files::{MergeDocuments, MergeHost, MergedDocument, merge_documents};
#[cfg(feature = "engine")]
pub use forms::{
    ConflictListArgs, ConflictListResult, ConflictPick, ConflictRow, ConflictSetArgs,
    ConflictSetResult, MergeArgs, MergeResult,
};
pub use settle::{Settled, settle_conflict};
pub use text::merge_texts;
pub use three_way::{DEFAULT_MAX_CONFLICTS, MergeOptions, MergeReport, MergeScope, merge3};
