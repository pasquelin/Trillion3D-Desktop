//! Versions and migration: the migration steps declared by the modules that own the types,
//! their registry, and their examples.
//!
//! Written by the lot scene-L1 (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.5, §3.22.5, §4).
//!
//! A step brings a type from version `n` to `n + 1`. It works on the value of the block
//! before it becomes the Rust type (`BlockValue`), so that a migration never keeps the old
//! type and the reading of the current type has no branch for old forms. Declared
//! operations are data (`ValueOp`); what no operation says is a pure function of the block,
//! or, rarely, of every block of the object (`ObjectValue`). Each step carries its example
//! before and after, checked by `MigrationRegistry::check_fixtures`, and the whole chain of
//! its type is replayed on it. The same step serves a file read and a world serialized in
//! memory (§3.22.5): both are read as values first.
//!
//! The version of the format itself (`t3dd.scene.v1`) is the first: no step brings an older
//! format up yet; one more recent than the engine is refused (`scene.format_too_new`).

mod block;
mod registry;
mod step;

pub use block::{BlockValue, ObjectValue};
pub use registry::{FixtureFailure, FixtureProblem, MigrationRegistry};
pub use step::{MigrationError, MigrationStep, StepAction, ValueOp, codes, next_version};
