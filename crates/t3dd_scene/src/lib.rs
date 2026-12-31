//! The scene document: the editable source of truth of a level, read and written as text
//! through the reflection, and projected into the worlds of the tracks.
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`.
//!
//! Only who edits or reads sources pays for the document: a shipped game loads cooked
//! scenes without it. The document lives in the world of its edit track, with one writer;
//! its projection into the other worlds goes through packets applied at the scene node of
//! each track's service batch. The module works only when it receives a command, and costs
//! nothing at rest.
//!
//! Each module below is written by one lot of the design (§14). The option `engine`, on by
//! default, carries everything that needs a world, the reflection or the commands; without
//! it, only the syntax of the format, the three-way merge and the tree of the diff compile.

#[cfg(feature = "engine")]
pub mod commands;
#[cfg(feature = "engine")]
pub mod compose;
pub mod diff;
#[cfg(feature = "engine")]
pub mod document;
#[cfg(feature = "engine")]
pub mod edit;
pub mod format;
#[cfg(feature = "engine")]
pub mod identity;
#[cfg(feature = "engine")]
pub mod index;
#[cfg(feature = "engine")]
pub mod load;
pub mod merge;
#[cfg(feature = "engine")]
pub mod migrate;
#[cfg(feature = "engine")]
pub mod module;
#[cfg(feature = "engine")]
pub mod project;
#[cfg(feature = "engine")]
pub mod save;
#[cfg(feature = "engine")]
pub mod settings;
#[cfg(feature = "engine")]
pub mod state;
// The aids the tests of this crate share, behind two barriers: the option `test-support`, which
// only a `[dev-dependencies]` asks, and the debug assertions, which no shipped build has.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;

pub use format::scan_types;

/// Fixed (format): the channel of the journal of the scene: another name than the module of its
/// resources, a channel of the journal, that happens to be the same word; one may change without
/// the other.
#[cfg(feature = "engine")]
pub(crate) const CHANNEL: &str = "scene";
