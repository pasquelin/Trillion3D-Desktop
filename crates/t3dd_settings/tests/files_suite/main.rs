//! The files of settings (`docs/design/reglages.md` §3.11, §3.12, §14 lot L3): reading the
//! files of the author and of the player and the command line, editing, creating and
//! merging the files of the author, migrating a file, and the files on the storage.

#[cfg(feature = "author-files")]
mod author_read;
mod choice_lists;
mod common;
#[cfg(feature = "author-files")]
mod edit;
#[cfg(feature = "author-files")]
mod merge;
mod migrate;
mod read;
mod storage;
