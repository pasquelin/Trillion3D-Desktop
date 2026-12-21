//! The files of settings (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.11, §3.12, §14 lot L3): reading the
//! files of the author and of the player and the command line, editing, creating and
//! merging the files of the author, migrating a file, and the files on the storage.

#[cfg(feature = "author-files")]
mod author_read;
#[cfg(feature = "author-files")]
mod author_values;
mod choice_lists;
mod common;
#[path = "../choices/edge_filter.rs"]
mod edge_filter;
#[cfg(feature = "author-files")]
mod edit;
#[cfg(feature = "author-files")]
mod merge;
mod migrate;
#[path = "../choices/pick_choice.rs"]
mod pick_choice;
mod read;
mod storage;
