//! The commands `setting.*` (`docs/design/reglages.md` §9, amendment 16; lot L4b), called as
//! a client calls them: through the registry of commands, the boundary of the main track, the
//! service batch that lends the settings service, and the jobs of the files.

mod admin_writes;
mod all_projects;
#[cfg(feature = "author-files")]
mod author;
mod choice_lists;
mod exchange;
#[cfg(feature = "author-files")]
mod files;
mod host;
mod keyed;
mod later;
mod order;
mod player;
#[cfg(feature = "author-files")]
mod profile_tables;
mod surface;
