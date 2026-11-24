//! The files of settings (`docs/design/reglages.md` §3.11, §3.12, §14 lot L3): reading the
//! files of the author and of the player and the command line, editing, creating and
//! merging the files of the author, migrating a file, and the files on the storage.

#[cfg(feature = "author-files")]
mod author_read;
mod common;
#[cfg(feature = "author-files")]
mod edit;
mod migrate;
mod read;
#[cfg(feature = "author-files")]
mod review2_author;
mod review2_player;
#[cfg(feature = "author-files")]
mod review_author;
mod review_player;
mod storage;
