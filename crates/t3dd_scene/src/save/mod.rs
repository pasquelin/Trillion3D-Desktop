//! Saving: snapshots by page, serialization in tasks, files replaced together, reload, files
//! changed on the disk, and game saves.
//!
//! Written by the lot scene-L6 (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.13, §3.22.5 to §3.22.8).
//!
//! - **The snapshot** (`SaveSnapshot`, in the document): the state of a document at the moment
//!   of `scene.save`, copied page by page under the budget of the boundary, a page an edit is
//!   about to change copied first; owned, handed to the background.
//! - **The serialization** (`SaveSerializer`): the canonical text of the snapshot, by the one
//!   writer of the documents, off the frame; a list longer than `scene.inline_array.max_values`
//!   refuses the save (`scene.heavy_inline_refused`).
//! - **The files** (`read_scene_file`, `check_unchanged`, `play_snapshot_path`): read and
//!   written only through the storage of the engine (`StorageBackend`): on a disk, in memory, in
//!   a browser, the same code; a file changed by another tool refuses the save
//!   (`command.conflict`); one `replace_files` writes every file of a save.

mod error;
mod files;
mod hints;
mod reload;
mod run;
mod serialize;
mod shards;

pub use crate::document::{Released, SaveSnapshot};
pub use error::{SaveError, codes};
pub(crate) use files::{OnDisk, check_path_length, into_text, on_disk};
pub use files::{ReadSceneFile, SaveFile, check_unchanged, play_snapshot_path, read_scene_file};
pub use reload::{
    ReloadApplied, ReloadOptions, ReloadWork, Reloaded, ReloadedDocument, begin_reload,
};
pub use run::{
    FileStamp, Recorded, SaveAs, SaveBegin, SaveOptions, SaveRun, SaveStorage, SaveWork, Saved,
    SavedState, begin_save, begin_save_in, snapshot_budget,
};
pub use serialize::{SaveLimits, SaveSerializer};
pub use shards::{ShardStamp, read_shards, shard_count_in, shard_count_of, shard_path};
pub(crate) use shards::{shard_count_of_head, shard_paths};
